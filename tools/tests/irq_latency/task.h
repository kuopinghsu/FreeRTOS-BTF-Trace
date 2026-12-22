#ifndef IRQ_TEST_TASK_H
#define IRQ_TEST_TASK_H
#include "FreeRTOS.h"
static inline TaskHandle_t xTaskGetCurrentTaskHandle(void) { return 0; }
static inline UBaseType_t uxTaskGetTaskNumber(TaskHandle_t h) { (void)h; return 0; }
#endif
