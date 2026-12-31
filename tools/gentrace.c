// Copyright (c) 2021 Kuoping Hsu
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in all
// copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE.

#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <inttypes.h>
#include <string.h>
#include <getopt.h>
#include <time.h>

#include "btf_trace.h"

#define VCD_SIG_RANGE (uint32_t)('~' - '!' + 1)

// Packed event-word bit-field layout (32 bits): [31:24] core ID, [23:0] btf_event_t value.
#define EVENT_MASK      0x00ffffffu
#define EVENT_SHIFT     0
#define COREID_MASK     0x7f000000u
#define COREID_SHIFT    24

static int timescale = 1;

/* A different identifier for every number: one character for the first 94,
 * two for the next 94 * 94, and so on. */
static char *get_vcdsig(
    uint32_t sig
) {
    static char str[8];
    int len = 0;

    str[len++] = (char)('!' + sig % VCD_SIG_RANGE);
    while ((sig /= VCD_SIG_RANGE) != 0) {
        sig--;
        str[len++] = (char)('!' + sig % VCD_SIG_RANGE);
    }
    str[len] = 0;

    return str;
}

void usage(void) {
    printf(
        "Convert trace data to VCD or BTF format\n"
        "\n"
        "Usage: gentrace [-h] [-v|-b] [-t 0|1] inputfile outfile\n\n"
        "       -h|--help                    help\n"
        "       -b|--btf                     generate btf file (default)\n"
        "       -v|--vcd                     generate vcd file\n"
    "       -t [0|1]|--timescale [0|1]   0: timescale ns, 1: timescale us (default)\n"
        "\n"
    );
}

static uint32_t last_timestamp = 0;
static uint64_t cyc_to_time_acc = 0;

/* Extend xGetCycles() 32-bit timestamps to 64-bit trace time (detect wrap). */
static uint64_t cyc_to_time(uint32_t timestamp, int frequency) {
    if (timestamp < last_timestamp) {
        cyc_to_time_acc += ((uint64_t)(UINT32_MAX) + 1) * (timescale ? 1000000LL : 1000000000LL) / frequency;
    }

    last_timestamp = timestamp;

    return ((uint64_t)timestamp * (timescale ? 1000000LL : 1000000000LL) / frequency) + cyc_to_time_acc;
}

static void reset_cyc_to_time(void) {
    last_timestamp = 0;
    cyc_to_time_acc = 0;
}

/* Layout of the loaded file. The table sizes come from its header: the firmware
 * may be built with other configMAX_TRACE_* values than this tool, so the
 * arrays of TRACE_DATA don't fit it. */
static uint64_t trace_file_size;
static uint64_t trace_event_offset;
static uint32_t trace_events_in_file;

static int read_layout(const TRACE_HEADER *h, long file_size)
{
    uint64_t present = 0;

    if (h->max_events == 0 || h->event_count > h->max_events ||
        h->current_index >= h->max_events ||
        h->max_taskname_len == 0 || h->max_taskname_len % 4 != 0) {
        printf("The sizes in the header of trace data are not correct.\n");
        return 0;
    }

    trace_file_size = (uint64_t)file_size;
    trace_event_offset = sizeof(TRACE_HEADER) + (uint64_t)h->max_tasks * h->max_taskname_len;
    if (trace_file_size > trace_event_offset) {
        present = (trace_file_size - trace_event_offset) / sizeof(EVENT);
    }
    if (present < h->max_events) {
        printf("Warning: the file is cut short, events may be missing.\n");
        trace_events_in_file = (uint32_t)present;
    } else {
        trace_events_in_file = h->max_events;
    }
    return 1;
}

/* Name of a task, or an empty string for an ID that has no slot in the table. */
static const char *get_taskname(
    TRACE *trace_data,
    int index
) {
    static char name[128];
    uint32_t task_id = (uint32_t)index;
    size_t len = trace_data->h.max_taskname_len;
    uint64_t offset = sizeof(TRACE_HEADER) + (uint64_t)task_id * len;

    name[0] = '\0';
    if (task_id < trace_data->h.max_tasks && offset + len <= trace_file_size) {
        if (len > sizeof(name) - 1) {
            len = sizeof(name) - 1;
        }
        memcpy(name, (const char *)trace_data + offset, len);
        name[len] = '\0';
    }
    return name;
}

/* NULL when the file ends before this event. */
static EVENT *get_event(
    TRACE *trace_data,
    uint32_t index
) {
    if (index >= trace_events_in_file) {
        return NULL;
    }
    return (EVENT *)((char *)trace_data + trace_event_offset) + index;
}

/* VCD $var identifiers must not contain whitespace, and a comma or a control
 * character would break the BTF row. */
static void vcd_sanitize_token(char *dst, size_t dst_size, const char *src)
{
    size_t i = 0;

    if (dst_size == 0) {
        return;
    }

    while (src[i] != '\0' && i + 1 < dst_size) {
        char c = src[i];

        if ((unsigned char)c <= ' ' || c == 0x7f || c == ',') {
            c = '_';
        }
        dst[i] = c;
        ++i;
    }
    dst[i] = '\0';
}

/* FreeRTOS SMP names idle tasks IDLE0..IDLE9 then IDLE:, IDLE;, ... because the
 * kernel suffix is (char)('0' + coreID) in one character (see prvCreateIdleTasks). */
static int trace_idle_core_from_name(const char *name)
{
    unsigned char suffix;

    if (strncmp(name, "IDLE", 4) != 0) {
        return -1;
    }

    suffix = (unsigned char) name[4];
    if (suffix == '\0' || name[5] != '\0') {
        return -1;
    }

    return (int) (suffix - (unsigned char) '0');
}

static void trace_format_taskname(
    char *dst,
    size_t dst_size,
    const char *raw_name
) {
    int core;

    if (dst_size == 0) {
        return;
    }

    core = trace_idle_core_from_name(raw_name);
    if (core >= 0) {
        snprintf(dst, dst_size, "IDLE%d", core);
    } else {
        vcd_sanitize_token(dst, dst_size, raw_name);
    }
}

static char display_name_bufs[2][128];
static int display_name_slot;

static void reset_display_tasknames(void)
{
    display_name_slot = 0;
}

static const char *display_taskname(
    TRACE *trace_data,
    int index
) {
    char *buf = display_name_bufs[display_name_slot & 1];

    display_name_slot++;
    trace_format_taskname(buf, sizeof(display_name_bufs[0]),
                          get_taskname(trace_data, index));
    return buf;
}

static char *get_vcd_taskname(
    TRACE *trace_data,
    int index,
    char *buf,
    size_t buf_size
) {
    char safe[128];

    trace_format_taskname(safe, sizeof(safe), get_taskname(trace_data, index));
    snprintf(buf, buf_size, "(%04u)%s", (unsigned)index, safe);
    return buf;
}

static int vcd_task_has_name(
    TRACE *trace_data,
    uint32_t task_id
) {
    if (task_id == 0 || task_id >= trace_data->h.max_tasks) {
        return 0;
    }

    return get_taskname(trace_data, (int)task_id)[0] != '\0';
}

static int trace_event_ring_overflow(const TRACE_HEADER *h)
{
    return h->max_events > 0 && h->event_count >= h->max_events;
}

static int trace_event_task_table_overflow(const TRACE *trace_data)
{
    uint32_t i;
    uint32_t current_index;
    EVENT *event;

    if (trace_data->h.event_count != trace_data->h.max_events) {
        current_index = 0;
    } else {
        current_index = trace_data->h.current_index;
    }

    for (i = 0; i < trace_data->h.event_count; i++) {
        event = get_event((TRACE *)trace_data, current_index);
        current_index = (current_index + 1) % trace_data->h.max_events;
        if (event == NULL) {
            continue;
        }
        switch (event->types & EVENT_MASK) {
            case TRACE_EVENT_TASK_SWITCHED_IN:
            case TRACE_EVENT_TASK_SWITCHED_OUT:
            case TRACE_EVENT_TASK_CREATE:
            case TRACE_EVENT_TASK_DELETE:
            case TRACE_EVENT_TASK_SUSPEND:
            case TRACE_EVENT_TASK_RESUME:
            case TRACE_EVENT_TASK_PRIORITY_SET:
            case TRACE_EVENT_TASK_PRIORITY_INHERIT:
            case TRACE_EVENT_TASK_PRIORITY_DISINHERIT:
            case TRACE_EVENT_TASK_SET_AFFINITY:
                if (event->param1 >= trace_data->h.max_tasks) {
                    return 1;
                }
                if (event->param1 > 0 &&
                    event->param1 < trace_data->h.max_tasks &&
                    !vcd_task_has_name((TRACE *)trace_data, event->param1)) {
                    return 1;
                }
                break;
            default:
                break;
        }
    }
    return 0;
}

static void write_btf_quality_meta(FILE *fout, const TRACE *trace_data)
{
    btf_quality_flags_t quality = {
        .ring_overflow = trace_event_ring_overflow(&trace_data->h),
        .task_table_overflow = trace_event_task_table_overflow(trace_data),
        .truncated = trace_events_in_file < trace_data->h.max_events,
    };
    btf_write_quality_meta(fout, &quality);
}

int genbtf(
    char *infile,
    char *outfile
) {
    TRACE *trace_data = NULL;
    FILE *fin = NULL, *fout = NULL;
    uint32_t i;
    uint32_t converted = 0;
    int *current_task;
    uint32_t current_index;
    uint64_t current_time;
    size_t result;
    long size;
    EVENT *event;
    time_t curr_time;
    struct tm* info;
    int ret = 1;

    if ((fin = fopen(infile, "rb")) == NULL) {
        printf("file %s not found\n", infile);
        goto cleanup;
    }
    if ((fout = fopen(outfile, "w")) == NULL) {
        printf("file %s can not be created\n", outfile);
        goto cleanup;
    }

    // get file size
    fseek(fin, 0, SEEK_END);
    size = ftell(fin);
    fseek(fin, 0, SEEK_SET);

    if (size <= (long)sizeof(TRACE_HEADER)) {
        printf("file too small\n");
        goto cleanup;
    }

    if ((trace_data = malloc((size_t)size)) == NULL) {
        printf("malloc error\n");
        goto cleanup;
    }

    result = fread((void*)trace_data, sizeof(char), (size_t)size, fin);
    if (result != (size_t)size) {
        printf("data read error\n");
        goto cleanup;
    }

    // Check header
    if (trace_data->h.header[0] != 'B' ||
        trace_data->h.header[1] != 'T' ||
        trace_data->h.header[2] != 'F' ||
        trace_data->h.header[3] != '2') {
        printf("The header of trace data is not correct.\n");
        goto cleanup;
    }

    // TODO: check endian. If this value is not 1, the rest values
    // should be converted to another endian. (big endian <-> little endian)
    if (trace_data->h.tag != 1) {
        printf("Incompatible endian\n");
        goto cleanup;
    }

    if (trace_data->h.version != TRACE_VERSION) {
        printf("Incompatible version\n");
        goto cleanup;
    }

    if (!read_layout(&trace_data->h, size)) {
        goto cleanup;
    }

    reset_cyc_to_time();

    if ((current_task = malloc(sizeof(int)*trace_data->h.num_cores)) == NULL) {
        printf("malloc fail\n");
        goto cleanup;
    }

    fprintf(fout,"#version 2.2.0\n");
    fprintf(fout,"#creator FreeRTOS trace logger\n");

    // Timestamp of the start of simulation or measurement. The format has to comply
    // with "ISO 8601 extended specification for representations of dates and times"
    // YYYY-MMDDTHH:MM:SS. The time should be in UTC time (indicated by a “Z” at the
    // end)
    time(&curr_time);
    info=gmtime(&curr_time);
    fprintf(fout,"#creationDate %04d-%02d-%02dT%02d:%02d:%02dZ\n", info->tm_year+1900,
            info->tm_mon+1, info->tm_mday, info->tm_hour, info->tm_min, info->tm_sec);

    if (timescale)
        fprintf(fout,"#timeScale us\n");
    else
        fprintf(fout,"#timeScale ns\n");

    write_btf_quality_meta(fout, trace_data);

    if (trace_data->h.event_count != trace_data->h.max_events) {
        current_index = 0;
    } else {
        current_index = trace_data->h.current_index;
    }

    event = get_event(trace_data, current_index);
    if (event == NULL) {
        event = get_event(trace_data, 0);
    }

    current_time = event ? cyc_to_time(event->timestamp, trace_data->h.core_clock) : 0;

    for(i = 0; i < trace_data->h.num_cores; i++) {
        fprintf(fout, "%" PRIu64 ",Core_%d,0,C,Core_%d,0,set_frequency,%d\n",
               current_time, i, i, trace_data->h.core_clock);

        current_task[i] = 0;
    }

    for(i = 0; i < trace_data->h.event_count; i++) {
        event = get_event(trace_data, current_index);
        current_index = (current_index + 1) % trace_data->h.max_events;
        if (event == NULL) {
            continue;
        }
        converted++;
        uint32_t coreid = ((uint32_t)(event->types & COREID_MASK)) >> COREID_SHIFT;

        current_time = cyc_to_time(event->timestamp, trace_data->h.core_clock);

        reset_display_tasknames();

        switch(event->types & EVENT_MASK) {
            case TRACE_EVENT_TASK_SWITCHED_IN:
                /* BTF 2.3: resume source must be the Core (not the previous task). */
                fprintf(fout, "%" PRIu64 ",Core_%d,0,T,%s[%d],0,%s,%s\n",
                        current_time,
                        coreid,
                        display_taskname(trace_data, (int)event->param1), (int)event->param1,
                        "resume",
                        "");
                break;
            case TRACE_EVENT_TASK_SWITCHED_OUT:
                fprintf(fout, "%" PRIu64 ",Core_%d,0,T,%s[%d],0,%s,%s\n",
                        current_time,
                        coreid,
                        display_taskname(trace_data, (int)event->param1), (int)event->param1,
                        "preempt",
                        "");
                if (coreid < trace_data->h.num_cores) {
                    current_task[coreid] = (int)event->param1;
                }
                break;
            case TRACE_EVENT_TASK_CREATE:
                fprintf(fout, "%" PRIu64 ",Core_%d,0,T,%s[%d],0,%s,%s pri:%d\n",
                        current_time,
                        coreid,
                        display_taskname(trace_data, (int)event->param1), (int)event->param1,
                        "preempt",
                        "create",
                        (int)event->param2);
                break;
            case TRACE_EVENT_TASK_DELETE:
                fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%s %s[%d]\n",
                        current_time,
                        coreid,
                        "task",
                        "trigger",
                        "delete",
                        display_taskname(trace_data, (int)event->param1),
                        event->param1);
                break;
            case TRACE_EVENT_TASK_SUSPEND:
                fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%s %s[%d]\n",
                        current_time,
                        coreid,
                        "task",
                        "trigger",
                        "suspend",
                        display_taskname(trace_data, (int)event->param1),
                        event->param1);
                break;
            case TRACE_EVENT_TASK_RESUME:
                fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%s %s[%d]\n",
                        current_time,
                        coreid,
                        "task",
                        "trigger",
                        "resume",
                        display_taskname(trace_data, (int)event->param1),
                        event->param1);
                break;
            case TRACE_EVENT_TASK_RESUME_FROM_ISR:
                fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%s\n",
                        current_time,
                        coreid,
                        "task",
                        "trigger",
                        "resume/isr");
                break;
            case TRACE_EVENT_TASK_PRIORITY_SET:
                fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%s %s[%d] pri:%d\n",
                        current_time,
                        coreid,
                        "task",
                        "trigger",
                        "set_priority",
                        display_taskname(trace_data, (int)event->param1),
                        event->param1,
                        (int)event->param2);
                break;
            case TRACE_EVENT_TASK_PRIORITY_INHERIT:
                fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%s %s[%d] pri:%d\n",
                        current_time,
                        coreid,
                        "task",
                        "trigger",
                        "priority_inherit",
                        display_taskname(trace_data, (int)event->param1),
                        event->param1,
                        (int)event->param2);
                break;
            case TRACE_EVENT_TASK_PRIORITY_DISINHERIT:
                fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%s %s[%d] pri:%d\n",
                        current_time,
                        coreid,
                        "task",
                        "trigger",
                        "priority_disinherit",
                        display_taskname(trace_data, (int)event->param1),
                        event->param1,
                        (int)event->param2);
                break;
            case TRACE_EVENT_TASK_SET_AFFINITY:
                /* Keep note format aligned with FreeRTOS-Trace/btf_trace.c
                 * btf_dump() (BTFViewer: affinity_set Name[id] 0xMASK). */
                fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%s %s[%d] 0x%x\n",
                        current_time,
                        coreid,
                        "task",
                        "trigger",
                        "affinity_set",
                        display_taskname(trace_data, (int)event->param1),
                        event->param1,
                        (unsigned)event->param2);
                break;
            case TRACE_EVENT_QUEUE_CREATE:
                switch(event->param1) {
                case QUEUE_TYPE_MUTEX:
                case QUEUE_TYPE_RECURSIVE_MUTEX:
                    fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%s 0x%08x\n",
                            current_time,
                            coreid,
                            "mutex",
                            "trigger",
                            "create",
                            (unsigned)event->param2);
                    break;
                case QUEUE_TYPE_COUNTING_SEM:
                case QUEUE_TYPE_BINARY_SEM:
                    fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%s 0x%08x\n",
                            current_time,
                            coreid,
                            "sem",
                            "trigger",
                            "create",
                            (unsigned)event->param2);
                    break;
                default:
                    fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%s 0x%08x\n",
                            current_time,
                            coreid,
                            "queue",
                            "trigger",
                            "create",
                            (unsigned)event->param2);
                }
                break;
            case TRACE_EVENT_QUEUE_SEND:
                switch(event->param1) {
                case QUEUE_TYPE_MUTEX:
                case QUEUE_TYPE_RECURSIVE_MUTEX:
                    fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%s 0x%08x\n",
                            current_time,
                            coreid,
                            "mutex",
                            "trigger",
                            "give",
                            (unsigned)event->param2);
                    break;
                case QUEUE_TYPE_COUNTING_SEM:
                case QUEUE_TYPE_BINARY_SEM:
                    fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%s 0x%08x\n",
                            current_time,
                            coreid,
                            "sem",
                            "trigger",
                            "give",
                            (unsigned)event->param2);
                    break;
                default:
                    fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%s 0x%08x\n",
                            current_time,
                            coreid,
                            "queue",
                            "trigger",
                            "send",
                            (unsigned)event->param2);
                }
                break;
            case TRACE_EVENT_QUEUE_RECEIVE:
                switch(event->param1) {
                case QUEUE_TYPE_MUTEX:
                case QUEUE_TYPE_RECURSIVE_MUTEX:
                    fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%s 0x%08x\n",
                            current_time,
                            coreid,
                            "mutex",
                            "trigger",
                            "take",
                            (unsigned)event->param2);
                    break;
                case QUEUE_TYPE_COUNTING_SEM:
                case QUEUE_TYPE_BINARY_SEM:
                    fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%s 0x%08x\n",
                            current_time,
                            coreid,
                            "sem",
                            "trigger",
                            "take",
                            (unsigned)event->param2);
                    break;
                default:
                    fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%s 0x%08x\n",
                            current_time,
                            coreid,
                            "queue",
                            "trigger",
                            "recv",
                            (unsigned)event->param2);
                }
                break;
            case TRACE_EVENT_QUEUE_DELETE:
                switch(event->param1) {
                case QUEUE_TYPE_MUTEX:
                case QUEUE_TYPE_RECURSIVE_MUTEX:
                    fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%s 0x%08x\n",
                            current_time,
                            coreid,
                            "mutex",
                            "trigger",
                            "delete",
                            (unsigned)event->param2);
                    break;
                case QUEUE_TYPE_COUNTING_SEM:
                case QUEUE_TYPE_BINARY_SEM:
                    fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%s 0x%08x\n",
                            current_time,
                            coreid,
                            "sem",
                            "trigger",
                            "delete",
                            (unsigned)event->param2);
                    break;
                default:
                    fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%s 0x%08x\n",
                            current_time,
                            coreid,
                            "queue",
                            "trigger",
                            "delete",
                            (unsigned)event->param2);
                }
                break;
            case TRACE_EVENT_TASK_INCREMENT_TICK:
                fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%d\n",
                        current_time,
                        coreid,
                        "TICK",
                        "trigger",
                        event->param1);
                break;
            case TRACE_EVENT_INTERRUPT_LATENCY:
                fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,interrupt_latency,0,trigger,irq:%" PRIu32 " ticks:%" PRIu32 " hz:%" PRIu32 "\n",
                        current_time, coreid, event->param1, event->param2,
                        trace_data->h.core_clock);
                break;
            case TRACE_EVENT_INTERVAL_START:
                fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%d tid:%d\n",
                        current_time,
                        coreid,
                        "interval_start",
                        "trigger",
                        (int)event->param1,
                        (int)event->param2);
                break;
            case TRACE_EVENT_INTERVAL_STOP:
                fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%d tid:%d\n",
                        current_time,
                        coreid,
                        "interval_stop",
                        "trigger",
                        (int)event->param1,
                        (int)event->param2);
                break;
            case TRACE_EVENT_TAG:
                fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%d\n",
                        current_time,
                        coreid,
                        "tag0_event",
                        "trigger",
                        event->param1);
                break;
            case TRACE_EVENT_TAG1:
                fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%d\n",
                        current_time,
                        coreid,
                        "tag1_event",
                        "trigger",
                        event->param1);
                break;
            case TRACE_EVENT_TAG2:
                fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%d\n",
                        current_time,
                        coreid,
                        "tag2_event",
                        "trigger",
                        event->param1);
                break;
            case TRACE_EVENT_TAG3:
                fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%d\n",
                        current_time,
                        coreid,
                        "tag3_event",
                        "trigger",
                        event->param1);
                break;
            case TRACE_EVENT_TAG4:
                fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%d\n",
                        current_time,
                        coreid,
                        "tag4_event",
                        "trigger",
                        event->param1);
                break;
            case TRACE_EVENT_TAG5:
                fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%d\n",
                        current_time,
                        coreid,
                        "tag5_event",
                        "trigger",
                        event->param1);
                break;
            case TRACE_EVENT_TAG6:
                fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%d\n",
                        current_time,
                        coreid,
                        "tag6_event",
                        "trigger",
                        event->param1);
                break;
            case TRACE_EVENT_TAG7:
                fprintf(fout, "%" PRIu64 ",Core_%d,0,STI,%s,0,%s,%d\n",
                        current_time,
                        coreid,
                        "tag7_event",
                        "trigger",
                        event->param1);
                break;
            default:
        fprintf(stderr, "Unknown event: %d\n", event->types);
        exit(1);
                break;
        }
    }

    printf("BTF %" PRIu32 " events converted\n", converted);

    ret = 0;

cleanup:
    if (fin) { fclose(fin); }
    if (fout) { fclose(fout); }
    if (trace_data) { free(trace_data); }
    return ret;
}

int genvcd(
    char *infile,
    char *outfile
) {
    TRACE *trace_data = NULL;
    FILE *fin = NULL, *fout = NULL;
    uint32_t i;
    uint32_t converted = 0;
    uint32_t current_index;
    size_t result;
    long size;
    int tick_id;
    int tick_high = 0;
    uint64_t tick_end = 0;
    int ret = 1;
    char vcd_name[160];

    if ((fin = fopen(infile, "rb")) == NULL) {
        printf("file %s not found\n", infile);
        goto cleanup;
    }
    if ((fout = fopen(outfile, "w")) == NULL) {
        printf("file %s can not be created\n", outfile);
        goto cleanup;
    }

    // get file size
    fseek(fin, 0, SEEK_END);
    size = ftell(fin);
    fseek(fin, 0, SEEK_SET);

    if (size <= (long)sizeof(TRACE_HEADER)) {
        printf("file too small\n");
        goto cleanup;
    }

    if ((trace_data = malloc((size_t)size)) == NULL) {
        printf("malloc error\n");
        goto cleanup;
    }

    result = fread((void*)trace_data, sizeof(char), (size_t)size, fin);
    if (result != (size_t)size) {
        printf("data read error\n");
        goto cleanup;
    }

    // Check header
    if (trace_data->h.header[0] != 'B' ||
        trace_data->h.header[1] != 'T' ||
        trace_data->h.header[2] != 'F' ||
        trace_data->h.header[3] != '2') {
        printf("The header of trace data is not correct.\n");
        goto cleanup;
    }

    // TODO: check endian. If this value is not 1, the rest values
    // should be converted to another endian. (big endian <-> little endian)
    if (trace_data->h.tag != 1) {
        printf("Incompatible endian\n");
        goto cleanup;
    }

    if (trace_data->h.version != TRACE_VERSION) {
        printf("Incompatible version\n");
        goto cleanup;
    }

    if (!read_layout(&trace_data->h, size)) {
        goto cleanup;
    }

    reset_cyc_to_time();

    // headers
    fprintf(fout,"$version\n");
    fprintf(fout,"    FreeRTOS trace logger\n");
    fprintf(fout,"$end\n");

    if (timescale)
        fprintf(fout,"$timescale 1us $end\n");
    else
        fprintf(fout,"$timescale 1ns $end\n");

    fprintf(fout,"$scope module task $end\n");

    // tick event
    tick_id = 0;
    fprintf(fout,"$var wire 1 %s %s $end\n", get_vcdsig(tick_id),
            "(0000)tick_event");

    /* task_id (uxTCBNumber) is not 1..task_count; declare every named slot. */
    for (i = 1; i < trace_data->h.max_tasks; i++ ) {
        if (!vcd_task_has_name(trace_data, i)) {
            continue;
        }
        fprintf(fout,"$var wire 1 %s %s $end\n", get_vcdsig((int)i),
                get_vcd_taskname(trace_data, (int)i, vcd_name, sizeof(vcd_name)));
    }

    fprintf(fout, "$upscope $end\n");
    fprintf(fout, "$enddefinitions $end\n");
    fprintf(fout, "$dumpvars\n");

    if (trace_data->h.event_count != trace_data->h.max_events) {
        current_index = 0;
    } else {
        current_index = trace_data->h.current_index;
    }

    for(i = 0; i < trace_data->h.event_count; i++) {
        EVENT *event = get_event(trace_data, current_index);
        current_index = (current_index + 1) % trace_data->h.max_events;
        if (event == NULL) {
            continue;
        }
        converted++;
        uint64_t current_time = cyc_to_time(event->timestamp, trace_data->h.core_clock);

        /* Events at the time of the tick come first: times must not go back. */
        if (tick_high && current_time >= tick_end) {
            fprintf(fout, "#%" PRIu64 "\n0%s\n", tick_end, get_vcdsig(tick_id));
            tick_high = 0;
        }

        fprintf(fout, "#%" PRIu64 "\n", current_time);

        switch(event->types & EVENT_MASK) {
            case TRACE_EVENT_TASK_SWITCHED_IN:
                if (!vcd_task_has_name(trace_data, event->param1)) {
                    break;
                }
                fprintf(fout, "1%s\n", get_vcdsig((int)event->param1));
                break;
            case TRACE_EVENT_TASK_SWITCHED_OUT:
                if (!vcd_task_has_name(trace_data, event->param1)) {
                    break;
                }
                fprintf(fout, "0%s\n", get_vcdsig((int)event->param1));
                break;
            case TRACE_EVENT_TASK_CREATE:
                if (!vcd_task_has_name(trace_data, event->param1)) {
                    break;
                }
                fprintf(fout, "0%s\n", get_vcdsig((int)event->param1));
                break;
            case TRACE_EVENT_TASK_DELETE:
                if (!vcd_task_has_name(trace_data, event->param1)) {
                    break;
                }
                fprintf(fout, "x%s\n", get_vcdsig((int)event->param1));
                break;
            case TRACE_EVENT_TASK_SUSPEND:
                if (!vcd_task_has_name(trace_data, event->param1)) {
                    break;
                }
                fprintf(fout, "0%s\n", get_vcdsig((int)event->param1));
                break;
            case TRACE_EVENT_TASK_RESUME:
            case TRACE_EVENT_TASK_RESUME_FROM_ISR:
                /* Only ready now; TASK_SWITCHED_IN follows when it runs. */
                break;
            case TRACE_EVENT_TASK_INCREMENT_TICK:
                fprintf(fout, "1%s\n", get_vcdsig(tick_id));
                tick_high = 1;
                tick_end = current_time + 1;
                break;
            default:
                break;
        }
    }
    if (tick_high) {
        fprintf(fout, "#%" PRIu64 "\n0%s\n", tick_end, get_vcdsig(tick_id));
    }

    printf("VCD %" PRIu32 " events converted\n", converted);

    ret = 0;

cleanup:
    if (fin) { fclose(fin); }
    if (fout) { fclose(fout); }
    if (trace_data) { free(trace_data); }
    return ret;
}

int main(int argc, char **argv) {
    char *infile = NULL;
    char *outfile = NULL;
    int btf = 1;

    int c;
    const char *optstring = "hvbt:";
    struct option opts[] = {
        {"help", 0, NULL, 'h'},
        {"vcd", 0, NULL, 'v'},
        {"btf", 0, NULL, 'b'},
        {"timescale", 1, NULL, 't'}
    };

    while((c = getopt_long(argc, argv, optstring, opts, NULL)) != -1) {
        switch(c) {
            case 'h':
                usage();
                return 1;
            case 'b':
                btf = 1;
                break;
            case 'v':
                btf = 0;
                break;
            case 't':
                timescale = atoi(optarg);
                break;
            default:
                usage();
                return 1;
        }
    }

    if (argc - optind >= 2) {
        infile  = argv[optind];
        outfile = argv[optind + 1];
    }

    if (!infile || !outfile) {
        usage();
        return 1;
    }

    return btf ? genbtf(infile, outfile) : genvcd(infile, outfile);
}

