#include <assert.h>
#include <stdint.h>
#include "FreeRTOS.h"
#include "btf_trace.h"

uint32_t mock_counter, mock_core, mock_lock;
UBaseType_t mock_enter_isr(void)
{
    assert(mock_lock == 0);
    mock_lock = 1;
    return 42;
}
void mock_exit_isr(UBaseType_t mask)
{
    assert(mock_lock == 1 && mask == 42);
    mock_lock = 0;
}

int main(void)
{
    btf_trace_interrupt_latency(7, 0, 1); /* disabled; no lock/write */
    btf_traceSTART();
    mock_counter = 0xfffffffdu;
    btf_trace_interrupt_latency(7, UINT32_MAX - 1U, 1U); /* wrap: 3 ticks */
    mock_core = configNUMBER_OF_CORES - 1;
    btf_trace_interrupt_latency(7, 3, 3); /* valid zero */
    btf_trace_interrupt_latency(7, 9, 8); /* inverted, invalid */
    btf_trace_interrupt_latency(3, 1, 11);
    assert(mock_lock == 0);
    btf_traceEND();
    btf_trace_interrupt_latency(7, 0, 1); /* stopped */
    assert(mock_lock == 0);
    return 0;
}
