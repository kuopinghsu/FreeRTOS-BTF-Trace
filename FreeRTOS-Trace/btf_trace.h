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

#ifndef __BTF_TRACE_H__
#define __BTF_TRACE_H__

#include <stdint.h>
#include <stdio.h>
#include <string.h>

#define TRACE_VER_MAJOR                 1
#define TRACE_VER_MINOR                 4
#define TRACE_VERSION                   ((TRACE_VER_MAJOR<<16)|TRACE_VER_MINOR)

#ifndef configMAX_TRACE_TASKS
#define configMAX_TRACE_TASKS           1024
#endif

#ifndef configMAX_TRACE_EVENTS
#define configMAX_TRACE_EVENTS          4096
#endif

#ifndef configMAX_TRACE_TASK_NAME_LEN
#define configMAX_TRACE_TASK_NAME_LEN   8
#endif

#define ALIGN4(n) (((n)+3)&~3u)

typedef enum {
    TRACE_EVENT_TASK_SWITCHED_IN         = 1,
    TRACE_EVENT_TASK_SWITCHED_OUT        = 2,
    TRACE_EVENT_TASK_CREATE              = 3,
    TRACE_EVENT_TASK_DELETE              = 4,
    TRACE_EVENT_TASK_SUSPEND             = 5,
    TRACE_EVENT_TASK_RESUME              = 6,
    TRACE_EVENT_TASK_RESUME_FROM_ISR     = 7,
    TRACE_EVENT_QUEUE_CREATE             = 8,
    TRACE_EVENT_QUEUE_SEND               = 9,
    TRACE_EVENT_QUEUE_RECEIVE            = 10,
    TRACE_EVENT_QUEUE_DELETE             = 11,
    TRACE_EVENT_TASK_INCREMENT_TICK      = 12,
    TRACE_EVENT_INTERVAL_START           = 13,
    TRACE_EVENT_INTERVAL_STOP            = 14,
    TRACE_EVENT_TASK_PRIORITY_SET        = 15,
    TRACE_EVENT_TASK_PRIORITY_INHERIT    = 16,
    TRACE_EVENT_TASK_PRIORITY_DISINHERIT = 17,
    TRACE_EVENT_TASK_SET_AFFINITY        = 18,
    TRACE_EVENT_INTERRUPT_LATENCY        = 19,
    TRACE_EVENT_TAG                      = 90,
    TRACE_EVENT_TAG1                     = 91,
    TRACE_EVENT_TAG2                     = 92,
    TRACE_EVENT_TAG3                     = 93,
    TRACE_EVENT_TAG4                     = 94,
    TRACE_EVENT_TAG5                     = 95,
    TRACE_EVENT_TAG6                     = 96,
    TRACE_EVENT_TAG7                     = 97
} event_t;

#define QUEUE_TYPE_BASE                 0U  // regular queue
#define QUEUE_TYPE_MUTEX                1U  // non-recursive mutex
#define QUEUE_TYPE_COUNTING_SEM         2U  // counting semaphore
#define QUEUE_TYPE_BINARY_SEM           3U  // binary semaphore
#define QUEUE_TYPE_RECURSIVE_MUTEX      4U  // recursive mutex

typedef struct {
    uint32_t    timestamp;
    uint32_t    param1;
    uint32_t    param2;
    event_t     types;
} EVENT;

typedef struct {
    char        header[4];
    uint32_t    tag;
    uint32_t    version;
    uint32_t    core_clock;
    uint32_t    num_cores;
    uint32_t    max_tasks;
    uint32_t    max_taskname_len;
    uint32_t    max_events;
    uint32_t    task_count;
    uint32_t    event_count;
    uint32_t    current_index;
} TRACE_HEADER;

typedef struct {
    uint8_t     task_lists[configMAX_TRACE_TASKS][ALIGN4(configMAX_TRACE_TASK_NAME_LEN+1)];
    EVENT       event_lists[configMAX_TRACE_EVENTS];
} TRACE_DATA;

typedef struct {
    TRACE_HEADER h;
    TRACE_DATA   d;
} TRACE;

void btf_traceSTART(void);
void btf_traceEND(void);
void btf_traceTAG(int t, int v);
void btf_traceINTERVAL_START(int id);
void btf_traceINTERVAL_STOP(int id);
void btf_trace_add_task(uint8_t *task_name, uint32_t task_id, uint32_t priority, event_t event);
void btf_trace_add_event(uint32_t param1, uint32_t param2, event_t event);
void btf_trace_increment_tick(uint32_t xTickCount);
/* Both endpoints are 32-bit samples of the same free-running trace clock.
 * Sample them before any trace/kernel lock, then call this recorder from a
 * FreeRTOS-safe ISR. Elapsed ticks use unsigned subtraction, so one 2^32
 * counter wrap between request and entry is preserved. A signed-negative
 * delta (more than 2^31-1 ticks) is rejected as an inverted sample and
 * counted; traceEND() prints the dropped-sample total. */
void btf_trace_interrupt_latency(uint32_t irq, uint32_t request_ticks,
                                 uint32_t entry_ticks);
void btf_dump(void);

/** Quality / integrity flags written as BTF `#key value` meta lines. */
typedef struct {
    int ring_overflow;
    int task_table_overflow;
    int truncated;
} btf_quality_flags_t;

/** Emit `#ringOverflow`, `#taskTableOverflow`, `#truncated` when set. */
static inline void btf_write_quality_meta(FILE *out, const btf_quality_flags_t *q)
{
    if (out == NULL || q == NULL) {
        return;
    }
    if (q->ring_overflow) {
        fprintf(out, "#ringOverflow true\n");
    }
    if (q->task_table_overflow) {
        fprintf(out, "#taskTableOverflow true\n");
    }
    if (q->truncated) {
        fprintf(out, "#truncated true\n");
    }
}

#endif // __BTF_TRACE_H__

