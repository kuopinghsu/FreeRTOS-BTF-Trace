#include <stdint.h>
#include "FreeRTOS.h"
#include "btf_trace.h"

uint32_t mock_counter, mock_core, mock_lock;
UBaseType_t mock_enter_isr(void)
{
    mock_lock = 1;
    return 42;
}
void mock_exit_isr(UBaseType_t mask)
{
    (void)mask;
    mock_lock = 0;
}

int main(void)
{
    int i;

    btf_traceSTART();
    for (i = 0; i < 5; i++) {
        btf_trace_interrupt_latency(7, 1, 2);
    }
    btf_traceEND();
    return 0;
}
