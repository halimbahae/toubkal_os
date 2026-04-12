// process/mod.rs — Cooperative Task Scheduler
//
// The Context struct layout differs per architecture:
//   AArch64: callee-saved x19–x30, SP  (matches context.s)
//   x86_64:  callee-saved rbx, rbp, r12–r15, rsp  (matches x86_64/context.s)

use alloc::vec::Vec;

mod lock;
pub use lock::IrqSafeMutex;

extern "C" {
    /// Switches execution from one task to another.
    /// x0 = &mut prev_task.context_ptr
    /// x1 = next_task.context_ptr
    fn cpu_switch_context(prev_ctx_ptr: *mut usize, next_ctx_ptr: usize);
}

pub struct Scheduler {
    pub tasks: Vec<Task>,
    pub current_task: usize,
}

impl Scheduler {
    pub fn new() -> Self {
        Self {
            tasks: Vec::new(),
            current_task: 0,
        }
    }
}

pub static SCHEDULER: Lazy<IrqSafeMutex<Scheduler>> = Lazy::new(|| {
    IrqSafeMutex::new(Scheduler::new())
});

// ── Architecture-specific Context ────────────────────────────────────────────

#[cfg(target_arch = "aarch64")]
#[repr(C)]
#[derive(Debug, Default, Clone)]
pub struct Context {
    pub x0:  u64, pub x1:  u64, pub x2:  u64, pub x3:  u64,
    pub x4:  u64, pub x5:  u64, pub x6:  u64, pub x7:  u64,
    pub x8:  u64, pub x9:  u64, pub x10: u64, pub x11: u64,
    pub x12: u64, pub x13: u64, pub x14: u64, pub x15: u64,
    pub x16: u64, pub x17: u64, pub x18: u64, pub x19: u64,
    pub x20: u64, pub x21: u64, pub x22: u64, pub x23: u64,
    pub x24: u64, pub x25: u64, pub x26: u64, pub x27: u64,
    pub x28: u64, pub x29: u64, pub x30: u64,
    pub sp:   u64,
    pub elr:  u64, // Exception Link Register (PC)
    pub spsr: u64, // Saved Processor State Register (PSTATE)
}

#[cfg(target_arch = "x86_64")]
#[repr(C)]
#[derive(Debug, Default, Clone)]
pub struct Context {
    pub rax: u64, pub rbx: u64, pub rcx: u64, pub rdx: u64,
    pub rsi: u64, pub rdi: u64, pub rbp: u64, pub r8:  u64,
    pub r9:  u64, pub r10: u64, pub r11: u64, pub r12: u64,
    pub r13: u64, pub r14: u64, pub r15: u64,
    pub rip:    u64, // Return address / Instruction pointer
    pub rsp:    u64, // Stack pointer
    pub rflags: u64, // CPU flags
}

// ── Task ─────────────────────────────────────────────────────────────────────

pub struct Task {
    pub _id:         usize,
    pub context_ptr: usize,  // Pointer to the Context structure on this task's stack
    pub _stack:      Vec<u8>, // owns the stack allocation — MUST NOT be dropped
}

use spin::Lazy;

// ── Init ──────────────────────────────────────────────────────────────────────

pub fn init() {
    let mut sched = SCHEDULER.lock();
    // Task 0 is the current execution context (kernel_main / shell loop).
    // It is already running on the boot stack, so we'll fill in context_ptr
    // when the first interrupt or yield happens.
    sched.tasks.push(Task {
        _id:         0,
        context_ptr: 0,
        _stack:      Vec::new(),
    });
}

// ── Spawn ─────────────────────────────────────────────────────────────────────

pub fn spawn(entry: fn()) {
    let mut sched = SCHEDULER.lock();
    let id    = sched.tasks.len();
    let stack = alloc::vec![0u8; 64 * 1024]; // 64 KiB per task

    // SP points to the TOP of the stack (grows downward).
    let sp_top = (stack.as_ptr() as usize + stack.len()) as u64;

    // We prepare the initial Context frame at the top of the stack.
    let ctx_size = core::mem::size_of::<Context>();
    let ctx_ptr  = (sp_top as usize - ctx_size) as *mut Context;

    unsafe {
        // Initialise the frame with zeros
        core::ptr::write_bytes(ctx_ptr, 0, 1);
        let context = &mut *ctx_ptr;

        #[cfg(target_arch = "aarch64")]
        {
            context.sp   = sp_top;
            context.elr  = entry as usize as u64;
            context.x30  = entry as usize as u64; // Fallback for ret-based resume
            context.spsr = 0x5; // EL1h with IRQs enabled
        }

        #[cfg(target_arch = "x86_64")]
        {
            context.rsp    = sp_top;
            context.rip    = entry as usize as u64;
            context.rflags = 0x202; // IF (Interrupt Flag) set
        }
    }

    sched.tasks.push(Task {
        _id: id,
        context_ptr: ctx_ptr as usize,
        _stack: stack 
    });
}

// ── Yield ─────────────────────────────────────────────────────────────────────

/// Preemptive timer tick handler.
///
/// Called from the architecture's IRQ handler.
/// Saves the interrupted context and returns the context of the next task to run.
pub fn timer_tick(ctx: *mut Context) -> *mut Context {
    let mut sched = SCHEDULER.lock();
    let total = sched.tasks.len();
    if total <= 1 {
        return ctx;
    }

    let current_idx = sched.current_task;
    let next_idx = (current_idx + 1) % total;

    // 1. Save the pointer to the context frame on the current stack.
    sched.tasks[current_idx].context_ptr = ctx as usize;

    // 2. Select next task
    sched.current_task = next_idx;

    // 3. Return the pointer to the next task's context frame.
    sched.tasks[next_idx].context_ptr as *mut Context
}

pub fn yield_now() {
    let mut sched = SCHEDULER.lock();
    let current_idx = sched.current_task;
    let total       = sched.tasks.len();

    if total <= 1 { return; }

    let next_idx = (current_idx + 1) % total;

    unsafe {
        let tasks_ptr = sched.tasks.as_mut_ptr();
        let prev_ptr = &mut (*tasks_ptr.add(current_idx)).context_ptr as *mut usize;
        let next_val = (*tasks_ptr.add(next_idx)).context_ptr;

        sched.current_task = next_idx;

        // Release the lock before jumping into the void
        drop(sched);

        cpu_switch_context(prev_ptr, next_val);
    }
}
