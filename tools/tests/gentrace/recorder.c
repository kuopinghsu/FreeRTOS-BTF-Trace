/* Records a short trace with the real recorder, for test_gentrace.py. */
#include <stdint.h>
#include "FreeRTOS.h"
#include "btf_trace.h"

uint32_t mock_counter, mock_core, mock_lock;
UBaseType_t mock_enter_isr(void) { return 0; }
void mock_exit_isr(UBaseType_t mask) { (void)mask; }

static void run_task(const char *name, uint32_t id)
{
    btf_trace_add_task((uint8_t *)name, id, 1, TRACE_EVENT_TASK_CREATE);
    btf_trace_add_event(id, 0, TRACE_EVENT_TASK_SWITCHED_IN);
    btf_trace_add_event(id, 0, TRACE_EVENT_TASK_SWITCHED_OUT);
}

int main(void)
{
    btf_traceSTART();
    run_task("Ctrl", 1);
    run_task("rx,tx\n", 2);
    run_task("Last", configMAX_TRACE_TASKS - 1);
    /* IDs without a slot in the name table. */
    run_task("Late", configMAX_TRACE_TASKS);
    run_task("Late", configMAX_TRACE_TASKS + 3);
    run_task("Late", 9000000);
    btf_traceEND();
    return 0;
}
