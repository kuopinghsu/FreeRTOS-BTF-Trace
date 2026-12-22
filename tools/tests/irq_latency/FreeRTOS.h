/* Minimal host-only FreeRTOS stubs for the trace recorder test. */
#ifndef IRQ_TEST_FREERTOS_H
#define IRQ_TEST_FREERTOS_H
#include <stdint.h>
#define configUSE_TRACE_FACILITY 1
#define configCPU_CLOCK_HZ 20000000U
typedef unsigned int UBaseType_t;
typedef void *TaskHandle_t;
extern uint32_t mock_counter, mock_core, mock_lock;
#define portGET_CORE_ID() (mock_core)
#define portGET_RUN_TIME_COUNTER_VALUE() (++mock_counter)
UBaseType_t mock_enter_isr(void);
void mock_exit_isr(UBaseType_t);
#define taskENTER_CRITICAL_FROM_ISR() mock_enter_isr()
#define taskEXIT_CRITICAL_FROM_ISR(mask) mock_exit_isr(mask)
#endif
