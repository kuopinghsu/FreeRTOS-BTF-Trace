/*
 * Demo/port/RISC-V/port.c
 *
 * Replaces FreeRTOS-Kernel/portable/GCC/RISC-V/port.c.
 * Supports both single-core (configNUMBER_OF_CORES == 1) and
 * SMP (configNUMBER_OF_CORES > 1) builds via preprocessor guards.
 *
 * Hardware (CLINT at 0x02000000):
 *   MSIP     : base + hartid * 4
 *   mtimecmp : base + 0x4000 + hartid * 8  (= configMTIMECMP_BASE_ADDRESS + …)
 *   mtime    : base + 0xBFF8               (= configMTIME_BASE_ADDRESS)
 *
 * No dependency on platform.h — CLINT access uses direct volatile pointers
 * and inline assembly.
 */

#include "FreeRTOS.h"
#include "task.h"
#include "portmacro.h"
#include <stdint.h>
#include <string.h>

/* ====================================================================
 * CLINT register access — no external header needed.
 * ==================================================================== */
#define portCLINT_BASE              ( 0x02000000UL )
#define portCLINT_MSIP_REG( hart )  \
    ( *( volatile uint32_t * )( portCLINT_BASE + 4UL * ( uint32_t )( hart ) ) )

/* ====================================================================
 * Symbols shared by both single-core and SMP paths.
 *
 * portContext.h (included by portASM.S) declares these via .extern even
 * in SMP builds.  In SMP builds they are only compatibility stubs —
 * the SMP trap handler never references them in code.
 * ==================================================================== */
#ifdef configTASK_RETURN_ADDRESS
    #define portTASK_RETURN_ADDRESS    configTASK_RETURN_ADDRESS
#else
    #define portTASK_RETURN_ADDRESS    0
#endif

size_t   xCriticalNesting   = ( size_t ) 0xaaaaaaaa;
size_t * pxCriticalNesting  = &xCriticalNesting;
size_t   xTaskReturnAddress = ( size_t ) portTASK_RETURN_ADDRESS;

extern void xPortStartFirstTask( void );

#if configBTF_IRQ_LATENCY
/* Direct-mode handler calls this after saving context, before re-arming MTIP.
 * Endpoints are the low 32 bits of the shared mtime/mtimecmp clock, the same
 * width as xGetCycles(). The sample is captured before trace-lock acquisition;
 * log time is intentionally later. Elapsed ticks are computed later with
 * unsigned 32-bit subtraction so a counter wrap remains correct. */
typedef struct {
    UBaseType_t deadline;
    UBaseType_t entry;
} PortIRQSample;

static uint32_t prvReadTimer32( uintptr_t uxAddress )
{
    return *( volatile uint32_t * ) uxAddress;
}

/* Each field is one XLEN word, so the ABI returns them in a0/a1. */
PortIRQSample xPortCaptureTimerLatency( void )
{
    const uint32_t ulEntry = prvReadTimer32( ( uintptr_t ) configMTIME_BASE_ADDRESS );
    const uintptr_t uxCompare = ( uintptr_t ) configMTIMECMP_BASE_ADDRESS
                              + 8UL * ( uintptr_t ) portGET_CORE_ID();
    const uint32_t ulDeadline = prvReadTimer32( uxCompare );
    return ( PortIRQSample ) { ulDeadline, ulEntry };
}
#endif

/* ====================================================================
 * SINGLE-CORE  (configNUMBER_OF_CORES == 1 or not defined)
 * ==================================================================== */
#if !defined( configNUMBER_OF_CORES ) || ( configNUMBER_OF_CORES == 1 )

/* ISR stack: use linker-symbol method (freertos_irq_stack_top defined in
 * linker.ld), or override with configISR_STACK_SIZE_WORDS.            */
#ifdef configISR_STACK_SIZE_WORDS
    static __attribute__( ( aligned( 16 ) ) )
    StackType_t xISRStack[ configISR_STACK_SIZE_WORDS ];
    const StackType_t xISRStackTop =
        ( StackType_t ) &xISRStack[
            configISR_STACK_SIZE_WORDS & ~( ( StackType_t ) portBYTE_ALIGNMENT_MASK ) ];
#else
    extern const uint32_t __freertos_irq_stack_top[];
    const StackType_t xISRStackTop = ( StackType_t ) __freertos_irq_stack_top;
#endif

/* Timer state referenced by portASM.S (portUPDATE_MTIMER_COMPARE_REGISTER). */
uint64_t        ullNextTime                          = 0ULL;
const uint64_t *pullNextTime                         = &ullNextTime;
const size_t    uxTimerIncrementsForOneTick          =
    ( size_t ) ( configCPU_CLOCK_HZ / configTICK_RATE_HZ );
UBaseType_t const ullMachineTimerCompareRegisterBase = configMTIMECMP_BASE_ADDRESS;
volatile uint64_t *pullMachineTimerCompareRegister   = NULL;

void vPortSetupTimerInterrupt( void )
{
    uint32_t           ulCurrentTimeHigh, ulCurrentTimeLow;
    volatile uint32_t *pulTimeHigh =
        ( volatile uint32_t * ) ( configMTIME_BASE_ADDRESS + 4UL );
    volatile uint32_t *pulTimeLow  =
        ( volatile uint32_t * ) configMTIME_BASE_ADDRESS;
    volatile uint32_t  ulHartId;

    __asm volatile( "csrr %0, mhartid" : "=r"( ulHartId ) );

    pullMachineTimerCompareRegister =
        ( volatile uint64_t * ) ( ullMachineTimerCompareRegisterBase +
                                  ( ulHartId * sizeof( uint64_t ) ) );

    do {
        ulCurrentTimeHigh = *pulTimeHigh;
        ulCurrentTimeLow  = *pulTimeLow;
    } while( ulCurrentTimeHigh != *pulTimeHigh );

    ullNextTime  = ( uint64_t ) ulCurrentTimeHigh;
    ullNextTime <<= 32ULL;
    ullNextTime |= ( uint64_t ) ulCurrentTimeLow;
    ullNextTime += ( uint64_t ) uxTimerIncrementsForOneTick;

    *pullMachineTimerCompareRegister = ullNextTime;
    ullNextTime += ( uint64_t ) uxTimerIncrementsForOneTick;
}

BaseType_t xPortStartScheduler( void )
{
    configASSERT( ( xISRStackTop & ( StackType_t ) portBYTE_ALIGNMENT_MASK ) == 0 );
    vPortSetupTimerInterrupt();
    /* Enable MTIE | MEIE. */
    __asm volatile( "csrs mie, %0" :: "r"( 0x880u ) : "memory" );
    xPortStartFirstTask();
    return pdFALSE; /* never reached */
}

#if ( configUSE_TICKLESS_IDLE != 0 )

static uint64_t prvReadMtime( void )
{
    volatile uint32_t *pulTimeHigh =
        ( volatile uint32_t * )( configMTIME_BASE_ADDRESS + 4UL );
    volatile uint32_t *pulTimeLow =
        ( volatile uint32_t * )configMTIME_BASE_ADDRESS;
    uint32_t ulHigh, ulLow;

    do
    {
        ulHigh = *pulTimeHigh;
        ulLow  = *pulTimeLow;
    } while( ulHigh != *pulTimeHigh );

    return ( ( ( uint64_t )ulHigh ) << 32ULL ) | ( uint64_t )ulLow;
}

void vPortSuppressTicksAndSleep( TickType_t xExpectedIdleTime )
{
    const uint64_t ullOneTick = ( uint64_t )uxTimerIncrementsForOneTick;
    const TickType_t xMaxSuppress =
        ( TickType_t )( UINT32_MAX / ( uint32_t )uxTimerIncrementsForOneTick );
    uint64_t ullLastTick, ullWake, ullNow, ullComplete;
    eSleepModeStatus eSleep;

    if( xExpectedIdleTime > xMaxSuppress )
        xExpectedIdleTime = xMaxSuppress;
    if( xExpectedIdleTime < ( TickType_t )2 )
        return;

    portDISABLE_INTERRUPTS();
    eSleep = eTaskConfirmSleepModeStatus();
    if( eSleep == eAbortSleep )
    {
        portENABLE_INTERRUPTS();
        return;
    }

    /* Stop periodic ticks: clear MTIE, program a single wake compare, keep
     * ullNextTime coherent so the first ISR after wake does not immediately
     * re-arm a short period. */
    __asm volatile( "csrc mie, %0" :: "r"( 0x80u ) : "memory" ); /* MTIE */

    /* Count from the last tick, not from now, so that the ticks stay on their
     * grid and the part of the tick that has passed already is not lost. */
    ullLastTick = *pullMachineTimerCompareRegister - ullOneTick;
    ullWake     = ullLastTick + ( ullOneTick * ( uint64_t )xExpectedIdleTime );
    *pullMachineTimerCompareRegister = ullWake;
    ullNextTime = ullWake + ullOneTick;

    __asm volatile( "csrs mie, %0" :: "r"( 0x80u ) : "memory" ); /* MTIE */
    portENABLE_INTERRUPTS();
    __asm volatile( "wfi" ::: "memory" );
    portDISABLE_INTERRUPTS();
    __asm volatile( "csrc mie, %0" :: "r"( 0x80u ) : "memory" );

    ullNow = prvReadMtime();
    if( ( *pullMachineTimerCompareRegister != ullWake ) || ( ullNow >= ullWake ) )
    {
        /* Slept to the end.  The timer ISR has counted the last tick and moved
         * the compare register on, or does so when MTIE is enabled below. */
        ullComplete = ( uint64_t )xExpectedIdleTime - 1ULL;
    }
    else
    {
        /* Another interrupt ended the sleep: count the whole ticks that have
         * passed and continue with the next one. */
        ullComplete = ( ullNow - ullLastTick ) / ullOneTick;
        ullNextTime = ullLastTick + ( ullOneTick * ( ullComplete + 1ULL ) );
        *pullMachineTimerCompareRegister = ullNextTime;
        ullNextTime += ullOneTick;
    }

    if( ullComplete > 0ULL )
        vTaskStepTick( ( TickType_t )ullComplete );

    __asm volatile( "csrs mie, %0" :: "r"( 0x80u ) : "memory" );
    portENABLE_INTERRUPTS();
}

#endif /* configUSE_TICKLESS_IDLE */

/* ====================================================================
 * SMP  (configNUMBER_OF_CORES > 1)
 * ==================================================================== */
#else /* configNUMBER_OF_CORES > 1 */

#if ( configNUMBER_OF_CORES > 128 )
    #error "port.c: configNUMBER_OF_CORES must not exceed 128."
#endif

#define portISR_STACK_WORDS 512u

/* Per-core ISR stacks sized to the actual core count, not the maximum.
 * xISRStackTops[] is indexed by mhartid in portASM.S; each hart
 * initialises its own entry inside vPortSetupTimerInterrupt(). */
static __attribute__( ( aligned( 16 ) ) )
StackType_t xISRStacks[ configNUMBER_OF_CORES ][ portISR_STACK_WORDS ];

StackType_t xISRStackTops[ configNUMBER_OF_CORES ];

/* Per-core timer state referenced by portASM.S. */
uint64_t           ullNextTimes[ configNUMBER_OF_CORES ];
volatile uint64_t *pullMachineTimerCompareRegisters[ configNUMBER_OF_CORES ];

const size_t uxTimerIncrementsForOneTick =
    ( size_t ) ( configCPU_CLOCK_HZ / configTICK_RATE_HZ );
UBaseType_t const ullMachineTimerCompareRegisterBase = configMTIMECMP_BASE_ADDRESS;

/* ---- TTAS spinlocks ---- */

/* The ISR lock is a RECURSIVE (owner + count) spinlock, mirroring the
 * Xtensa xt_mutex design.  This allows the same core to re-acquire it
 * via taskENTER_CRITICAL_FROM_ISR() while already holding it (e.g.
 * inside vTaskSwitchContext which holds both locks before calling the
 * traceTASK_SWITCHED_OUT/IN hooks).                                   */
typedef struct
{
    volatile uint32_t owner; /* hartid + 1, or 0 when free              */
    volatile uint32_t count; /* recursion depth                         */
} ISRLock_t;

static ISRLock_t xISRLock = { 0u, 0u };
/* 0/1 lock word. amoswap always writes the new value, so it cannot be used
 * on the owner-id field: a losing hart would overwrite the real owner. */
static volatile uint32_t xISRLockRaw = 0u;

/* The task lock must be RECURSIVE (per-core reference-counted) because
 * the FreeRTOS SMP V11 kernel acquires it in two nested ways:
 *   1. vTaskSuspendAll()   → portGET_TASK_LOCK (direct, count 0→1)
 *   2. xTaskResumeAll()    → taskENTER_CRITICAL → vTaskEnterCritical
 *                            → portGET_TASK_LOCK if nesting==0 (count 1→2)
 *      then portRELEASE_TASK_LOCK inside the body (count 2→1)
 *      then taskEXIT_CRITICAL → portRELEASE_TASK_LOCK (count 1→0)
 * A plain TAS spinlock would deadlock at step 2 on the same core.
 * We implement recursion by tracking the owner core and a per-core
 * acquisition count; the underlying AMO lock is only taken/released
 * when the count transitions 0↔1.                                    */
#define portNO_OWNER  ( ( uint32_t ) 0xFFFFFFFFu )

static volatile uint32_t xTaskLockRaw   = 0u;          /* 0=free, 1=held */
static volatile uint32_t xTaskLockOwner = portNO_OWNER; /* owning hart id */
static volatile uint32_t xTaskLockDepth = 0u;           /* recursion depth */

static void prvSpinLockRaw( volatile uint32_t *pLock )
{
    uint32_t prev;
    do {
        while( *pLock != 0u )
            __asm__ volatile( "" ::: "memory" );
        __asm__ volatile(
            "amoswap.w.aqrl %0, %2, (%1)"
            : "=r"( prev )
            : "r"( pLock ), "r"( 1u )
            : "memory" );
    } while( prev != 0u );
}

static void prvSpinUnlockRaw( volatile uint32_t *pLock )
{
    __asm__ volatile( "fence rw, rw" ::: "memory" );
    *pLock = 0u;
}

void vPortGetTaskLock( void )
{
    uint32_t hartid;
    __asm__ volatile( "csrr %0, mhartid" : "=r"( hartid ) );

    if( xTaskLockOwner == hartid )
    {
        /* Same core re-acquiring: just increment depth. */
        xTaskLockDepth++;
        __asm__ volatile( "" ::: "memory" );
    }
    else
    {
        /* Different core (or first acquisition): spin on raw lock. */
        prvSpinLockRaw( &xTaskLockRaw );
        xTaskLockOwner = hartid;
        xTaskLockDepth = 1u;
    }
}

void vPortReleaseTaskLock( void )
{
    if( xTaskLockDepth > 1u )
    {
        xTaskLockDepth--;
        __asm__ volatile( "" ::: "memory" );
    }
    else
    {
        xTaskLockOwner = portNO_OWNER;
        xTaskLockDepth = 0u;
        prvSpinUnlockRaw( &xTaskLockRaw );
    }
}

void vPortGetISRLock( void )
{
    uint32_t hartid;
    __asm__ volatile( "csrr %0, mhartid" : "=r"( hartid ) );
    uint32_t id = hartid + 1u; /* 0 is reserved for "free" */

    if( xISRLock.owner == id )
    {
        /* Same core re-acquiring: just increment depth. */
        xISRLock.count++;
        __asm__ volatile( "" ::: "memory" );
    }
    else
    {
        prvSpinLockRaw( &xISRLockRaw );
        xISRLock.owner = id;
        xISRLock.count = 1u;
    }
}

void vPortReleaseISRLock( void )
{
    uint32_t hartid;
    __asm__ volatile( "csrr %0, mhartid" : "=r"( hartid ) );

    if( xISRLock.owner == ( hartid + 1u ) )
    {
        if( xISRLock.count > 1u )
        {
            xISRLock.count--;
            __asm__ volatile( "" ::: "memory" );
        }
        else
        {
            xISRLock.count = 0u;
            xISRLock.owner = 0u;
            prvSpinUnlockRaw( &xISRLockRaw );
        }
    }
}

/* ---- xPortTimerTickHandler -------------------------------------------
 * Called from the SMP timer ISR (portASM.S) instead of calling
 * xTaskIncrementTick() directly.
 *
 * FreeRTOS SMP V11 requires xTaskIncrementTick() to be called while:
 *   (a) the task lock is held  — protects ready/delayed lists
 *   (b) the ISR lock is held   — held by vTaskEnterCriticalFromISR
 *   (c) critical nesting > 0   — asserted by prvYieldForTask()
 *
 * Calling xTaskIncrementTick() raw from assembly violates (b) and (c),
 * causing a configASSERT spin when a delayed task's timeout expires.
 *
 * Trace-timing note: the BTF STI TICK timestamp is stamped inside
 * xTaskIncrementTick() (via traceTASK_INCREMENT_TICK), i.e. AFTER both
 * vPortGetTaskLock() and vTaskEnterCriticalFromISR() above have returned —
 * not at the moment the MTIP interrupt actually landed. The underlying
 * mtimecmp re-arm (portSMPupdateMtimerCompareRegister) is unconditional and
 * drift-free for every core, so the real hardware interrupt IS exactly
 * periodic; what's visible in the trace is how long core 0 had to wait for
 * these two locks before it could log the tick. That wait is not a bug —
 * it's inherent to FreeRTOS SMP's lock-serialized tick handling, and it
 * gets worse the more cores are contending for the same two spinlocks (task
 * lock + ISR lock), since any core's critical section anywhere in the
 * kernel can hold one of them when core 0's tick fires. Measured on this
 * demo (context-switch-stress workload, TICKLESS=0): tick-interval CV rises
 * from ~0.4% at 1 core to ~23% at 8 cores as contention increases — high
 * enough, at 8 cores, to cross BTFViewer's coefficient-of-variation
 * tickless-mode threshold (_TICK_HEALTH_TICKLESS_CV / TICKLESS_CV_THRESHOLD
 * = 0.05) and have a genuinely tick-full trace misreported as "(TICKLESS)"
 * in the viewer's Trace Health panel, even though configUSE_TICKLESS_IDLE
 * is 0 and vPortSuppressTicksAndSleep() was never compiled in. In short:
 * the tick doesn't actually go tickless — SMP lock-wait jitter on a busy,
 * many-core build can just look like it did, by the same yardstick that
 * correctly flags genuine tickless idle. A single- or dual-core comparison
 * (e.g. many Xtensa/ESP32 configs) won't show this, simply because it isn't
 * contending for the same locks across as many cores.
 * -------------------------------------------------------------------- */
BaseType_t xPortTimerTickHandler( void )
{
    UBaseType_t uxSavedInterruptStatus;
    BaseType_t  xSwitchRequired;

    /* Lock ordering: task lock first, then ISR lock (via FromISR call). */
    vPortGetTaskLock();
    uxSavedInterruptStatus = vTaskEnterCriticalFromISR(); /* ISR lock + nesting++ */

    xSwitchRequired = xTaskIncrementTick();

    vTaskExitCriticalFromISR( uxSavedInterruptStatus );   /* ISR lock + nesting-- */
    vPortReleaseTaskLock();

    return xSwitchRequired;
}

/* ---- portYIELD_CORE: assert MSIP on target hart ---- */
void vPortYieldCore( BaseType_t xCoreID )
{
    portCLINT_MSIP_REG( xCoreID ) = 1u;
}

/* ---- Per-core timer setup ---- */
void vPortSetupTimerInterrupt( void )
{
    uint32_t           ulCurrentTimeHigh, ulCurrentTimeLow;
    volatile uint32_t *pulTimeHigh =
        ( volatile uint32_t * ) ( configMTIME_BASE_ADDRESS + 4UL );
    volatile uint32_t *pulTimeLow  =
        ( volatile uint32_t * ) configMTIME_BASE_ADDRESS;
    volatile uint32_t  ulHartId;

    __asm volatile( "csrr %0, mhartid" : "=r"( ulHartId ) );

    xISRStackTops[ ulHartId ] =
        ( StackType_t ) &xISRStacks[ ulHartId ][
            portISR_STACK_WORDS & ~( ( size_t ) portBYTE_ALIGNMENT_MASK ) ];

    pullMachineTimerCompareRegisters[ ulHartId ] =
        ( volatile uint64_t * ) ( ullMachineTimerCompareRegisterBase +
                                  ( ulHartId * sizeof( uint64_t ) ) );

    if( ulHartId == 0U )
    {
        /* Hart 0 owns the FreeRTOS tick: local MTIP drives xTaskIncrementTick.
         * Other cores are synchronised via MSIP (portYIELD_CORE) from the kernel. */
        do {
            ulCurrentTimeHigh = *pulTimeHigh;
            ulCurrentTimeLow  = *pulTimeLow;
        } while( ulCurrentTimeHigh != *pulTimeHigh );

        ullNextTimes[ 0 ]  = ( uint64_t ) ulCurrentTimeHigh;
        ullNextTimes[ 0 ] <<= 32ULL;
        ullNextTimes[ 0 ] |= ( uint64_t ) ulCurrentTimeLow;
        ullNextTimes[ 0 ] += ( uint64_t ) uxTimerIncrementsForOneTick;

        *pullMachineTimerCompareRegisters[ 0 ] = ullNextTimes[ 0 ];
        ullNextTimes[ 0 ] += ( uint64_t ) uxTimerIncrementsForOneTick;

        /* MTIE | MSIE | MEIE */
        __asm volatile( "csrs mie, %0" :: "r"( 0x888u ) : "memory" );
    }
    else
    {
#if configBTF_IRQ_LATENCY
        /* Measurement-only local MTIP; only hart 0 increments kernel ticks.
         * Reconstruct the 64-bit deadline from 32-bit halves; retry if the
         * high word changes while the low word wraps. */
        do {
            ulCurrentTimeHigh = *pulTimeHigh;
            ulCurrentTimeLow  = *pulTimeLow;
        } while( ulCurrentTimeHigh != *pulTimeHigh );

        ullNextTimes[ ulHartId ]  = ( uint64_t ) ulCurrentTimeHigh;
        ullNextTimes[ ulHartId ] <<= 32ULL;
        ullNextTimes[ ulHartId ] |= ( uint64_t ) ulCurrentTimeLow;
        ullNextTimes[ ulHartId ] += ( uint64_t ) uxTimerIncrementsForOneTick;
        *pullMachineTimerCompareRegisters[ ulHartId ] = ullNextTimes[ ulHartId ];
        ullNextTimes[ ulHartId ] += uxTimerIncrementsForOneTick;
        __asm volatile( "csrs mie, %0" :: "r"( 0x888u ) : "memory" );
#else
        /* Secondary harts: no local tick timer — only IPI (MSIP) and external IRQs. */
        *pullMachineTimerCompareRegisters[ ulHartId ] = UINT64_MAX;

        /* MSIE | MEIE (no MTIE). */
        __asm volatile( "csrs mie, %0" :: "r"( 0x808u ) : "memory" );
#endif
    }
}

/* ---- xPortStartScheduler (called only from hart 0) ---- */
BaseType_t xPortStartScheduler( void )
{
    configASSERT( ( xISRStackTops[ 0 ] & ( StackType_t ) portBYTE_ALIGNMENT_MASK ) == 0 );
    vPortSetupTimerInterrupt();
    xPortStartFirstTask();
    return pdFALSE; /* never reached */
}

/* ---- vPortSecondaryHartEntry (called by harts 1..N-1 from crt0.S) ---- */
void vPortSecondaryHartEntry( void )
{
    extern void freertos_risc_v_trap_handler( void );
    extern void * volatile pxCurrentTCBs[ configNUMBER_OF_CORES ];
    volatile uint32_t ulHartId;

    __asm volatile( "csrr %0, mhartid" : "=r"( ulHartId ) );

    /* Install trap handler (was previously done in main() before this call). */
    __asm volatile( "csrw mtvec, %0" : : "r"( freertos_risc_v_trap_handler ) : "memory" );

    /* Wait until hart 0 has started the scheduler and populated our TCB slot. */
    while( xTaskGetSchedulerState() == taskSCHEDULER_NOT_STARTED )
    {
        __asm volatile( "" ::: "memory" );
    }
    while( pxCurrentTCBs[ ulHartId ] == NULL )
    {
        __asm volatile( "" ::: "memory" );
    }

    vPortSetupTimerInterrupt();
    xPortStartFirstTask();
    /* never reached */
}

#if ( configUSE_TICKLESS_IDLE != 0 )

static uint64_t prvReadMtimeSmp( void )
{
    volatile uint32_t *pulTimeHigh =
        ( volatile uint32_t * )( configMTIME_BASE_ADDRESS + 4UL );
    volatile uint32_t *pulTimeLow =
        ( volatile uint32_t * )configMTIME_BASE_ADDRESS;
    uint32_t ulHigh, ulLow;

    do
    {
        ulHigh = *pulTimeHigh;
        ulLow  = *pulTimeLow;
    } while( ulHigh != *pulTimeHigh );

    return ( ( ( uint64_t )ulHigh ) << 32ULL ) | ( uint64_t )ulLow;
}

void vPortSuppressTicksAndSleep( TickType_t xExpectedIdleTime )
{
    const uint64_t ullOneTick = ( uint64_t )uxTimerIncrementsForOneTick;
    const TickType_t xMaxSuppress =
        ( TickType_t )( UINT32_MAX / ( uint32_t )uxTimerIncrementsForOneTick );
    uint64_t ullLastTick, ullWake, ullNow, ullComplete;
    eSleepModeStatus eSleep;
    BaseType_t xCore = portGET_CORE_ID();

    /* Only hart 0 owns the FreeRTOS tick timer. */
    if( xCore != 0 )
    {
        portDISABLE_INTERRUPTS();
        if( eTaskConfirmSleepModeStatus() == eAbortSleep )
        {
            portENABLE_INTERRUPTS();
            return;
        }
        portENABLE_INTERRUPTS();
        __asm volatile( "wfi" ::: "memory" );
        return;
    }

    if( xExpectedIdleTime > xMaxSuppress )
        xExpectedIdleTime = xMaxSuppress;
    if( xExpectedIdleTime < ( TickType_t )2 )
        return;

    portDISABLE_INTERRUPTS();
    eSleep = eTaskConfirmSleepModeStatus();
    if( eSleep == eAbortSleep )
    {
        portENABLE_INTERRUPTS();
        return;
    }

    __asm volatile( "csrc mie, %0" :: "r"( 0x80u ) : "memory" );

    /* Same tick grid as in the single-core version above. */
    ullLastTick = *pullMachineTimerCompareRegisters[ 0 ] - ullOneTick;
    ullWake     = ullLastTick + ( ullOneTick * ( uint64_t )xExpectedIdleTime );
    *pullMachineTimerCompareRegisters[ 0 ] = ullWake;
    ullNextTimes[ 0 ] = ullWake + ullOneTick;

    __asm volatile( "csrs mie, %0" :: "r"( 0x80u ) : "memory" );
    portENABLE_INTERRUPTS();
    __asm volatile( "wfi" ::: "memory" );
    portDISABLE_INTERRUPTS();
    __asm volatile( "csrc mie, %0" :: "r"( 0x80u ) : "memory" );

    ullNow = prvReadMtimeSmp();
    if( ( *pullMachineTimerCompareRegisters[ 0 ] != ullWake ) || ( ullNow >= ullWake ) )
    {
        /* The timer ISR counts the last tick. */
        ullComplete = ( uint64_t )xExpectedIdleTime - 1ULL;
    }
    else
    {
        ullComplete = ( ullNow - ullLastTick ) / ullOneTick;
        ullNextTimes[ 0 ] = ullLastTick + ( ullOneTick * ( ullComplete + 1ULL ) );
        *pullMachineTimerCompareRegisters[ 0 ] = ullNextTimes[ 0 ];
        ullNextTimes[ 0 ] += ullOneTick;
    }

    if( ullComplete > 0ULL )
        vTaskStepTick( ( TickType_t )ullComplete );

    __asm volatile( "csrs mie, %0" :: "r"( 0x80u ) : "memory" );
    portENABLE_INTERRUPTS();
}

#endif /* configUSE_TICKLESS_IDLE */

#endif /* configNUMBER_OF_CORES */
