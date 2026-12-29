// What the game's compiler relies on and Rust has no word for: thread variables read without
// the program's index, as index 0, and a fault caught by the program's own tables.
#include <excpt.h>
#include <windows.h>

extern unsigned int _tls_index;
static __thread int of_a_thread = 77;

int index_of_the_thread_variables(void) { return (int)_tls_index; }

int *variable_of_this_thread(void) { return &of_a_thread; }

__declspec(noinline) static void fault(void) { *(volatile int *)16 = 1; }

int a_fault_is_caught(void)
{
    __try {
        fault();
    } __except (GetExceptionCode() == EXCEPTION_ACCESS_VIOLATION ? EXCEPTION_EXECUTE_HANDLER : EXCEPTION_CONTINUE_SEARCH) {
        return 1;
    }
    return 0;
}

// What the game asks of the console's processor and other processors, or emulators, lack. A
// loop as the game's: the line is watched, and the wait is over by itself.
int a_wait_for_a_line_ends(void)
{
    static volatile int line = 1;
    for (int turn = 0; turn < 1000; turn++) {
        __asm__ volatile(".byte 0x0f, 0x01, 0xfa" : : "a"(&line), "c"(0), "d"(0) : "memory");
        if (!line)
            return 0;
        __asm__ volatile(".byte 0x0f, 0x01, 0xfb" : : "a"(0), "b"(1000), "c"(2) : "memory");
    }
    return 1;
}

int a_line_is_cleared(void)
{
    static __declspec(align(64)) unsigned char lines[192];
    for (int place = 0; place < 192; place++)
        lines[place] = 0xaa;
    __asm__ volatile(".byte 0x0f, 0x01, 0xfc; clwb %1" : : "a"(lines + 69), "m"(lines[0]) : "memory");
    int as_expected = 1;
    for (int place = 0; place < 192; place++)
        as_expected &= lines[place] == (place / 64 == 1 ? 0 : 0xaa);
    return as_expected;
}

unsigned long long eight_bits_put_at_16(unsigned long long into, unsigned long long bits)
{
    __asm__("movq %0, %%xmm0; movq %1, %%xmm1; insertq $16, $8, %%xmm1, %%xmm0; movq %%xmm0, %0"
            : "+r"(into) : "r"(bits) : "xmm0", "xmm1");
    return into;
}

// A stop the program puts there itself, with text in a register.
__declspec(noinline) static void stop(const char *why) { __asm__ volatile("int3" : : "c"(why)); }

int a_stop_is_caught(const char *why)
{
    __try {
        stop(why);
    } __except (GetExceptionCode() == EXCEPTION_BREAKPOINT ? EXCEPTION_EXECUTE_HANDLER : EXCEPTION_CONTINUE_SEARCH) {
        return 1;
    }
    return 0;
}

// A call to where no code can be, as a damaged pointer leads to; the handler goes back from it.
#define NOWHERE 0x10000000145CBull

static LONG CALLBACK go_back_from_nowhere(EXCEPTION_POINTERS *fault)
{
    CONTEXT *context = fault->ContextRecord;
    if (context->Rip != NOWHERE)
        return EXCEPTION_CONTINUE_SEARCH;
    context->Rip = *(DWORD64 *)context->Rsp;
    context->Rsp += 8;
    return EXCEPTION_CONTINUE_EXECUTION;
}

void call_nowhere(void)
{
    void *handler = AddVectoredExceptionHandler(0, go_back_from_nowhere);
    ((void (*)(void))NOWHERE)();
    RemoveVectoredExceptionHandler(handler);
}

// The game's code at the places the host changes for the size of the picture, byte for byte.
__asm__(
    ".text\n.p2align 4\n"
    "the_games_call: push %rsi; push %rbx; sub $0x28, %rsp; mov %rcx, %rsi; sub $0xC98, %rsi; mov %edx, %ebx\n"
    ".byte 0x48,0x81,0xC6,0x98,0x0C,0,0; .byte 0x89,0xDA,0x48,0x89,0xF1; call the_settings; add $0x28, %rsp; pop %rbx; pop %rsi; ret\n"
    ".p2align 4\n"
    "the_settings: push %rsi; mov %rcx, %rsi\n"
    ".byte 0x8B,0x0D; .long 0f-.-4; 0: .byte 0x8B,0x86,4,2,0,0,0x39,0xC1,0x75,0x0D,0x8B,0x96,8,2,0,0; call 1f; .byte 0xEB,0\n"
    "mov 0x208(%rsi), %eax; shl $32, %rax; mov 0x204(%rsi), %edx; or %rdx, %rax; pop %rsi; 1: ret\n"
    ".p2align 4\n"
    "the_choice: mov $0x40, %cl; xor %eax, %eax\n"
    ".byte 0x80,0xE1,0x40,0x80,0xF9,1,0xB9,7,0,0,0,0x83,0xD9,0,0x84,0xC0,0xB8,6,0,0,0,0x0F,0x45,0xC1; ret\n"
    ".p2align 4\n"
    "the_size_to_draw: .byte 0x41,0x56,0x56,0x57,0x53,0x48,0x83,0xEC,0x28,0x44,0x89,0xCB,0x4C,0x89,0xC6,0x48,0x89,0xD7,0x49,0x89,0xCE\n"
    "call 2f; .byte 0x0F,0xB6,0xC0,0x41,0x89,0x86,0x90,0,0,0,0x84,0xC0\n"
    "movl $1, (%rdi); movl $2, (%rsi); add $0x28, %rsp; pop %rbx; pop %rdi; pop %rsi; pop %r14; ret\n"
    "2: mov $5, %eax; ret\n"
    ".p2align 4\n"
    "the_room_left: mov %rcx, %rax; .byte 0x48,0x3D,0xFF,0xFF,0x1F,0,0x76,1,0xCC; mov $1, %eax; ret\n"
    ".section .rdata,\"dr\"\n.p2align 3\nthe_methods: .quad the_size_to_draw\n.text\n");
extern unsigned long long the_games_call(void *settings, unsigned by_the_player);
extern int the_choice(void), the_room_left(unsigned long long left);
extern void (*const volatile the_methods[1])(void *, unsigned *, unsigned *, unsigned, unsigned);

int the_picture_is_as_asked(void)
{
    static unsigned settings[0x210 / 4], upscaler[0x94 / 4];
    unsigned width = 0, height = 0;
    the_methods[0](upscaler, &width, &height, 2560, 1440);
    return the_games_call(settings, 1) == (1440ull << 32 | 2560) && settings[0x204 / 4] == 2560 && the_choice() == 7
        && the_room_left(1 << 30) == 1 && width == 1344 && height == 756 && upscaler[0x90 / 4] == 5;
}

// The game's table of drawn things: its two functions with the instructions the host looks for,
// and a table of two groups.
struct group { unsigned char marks[16]; unsigned places[16][2]; };
struct { unsigned group_count, thing_count; struct group *groups; } the_table;
struct pool { unsigned long long begins; unsigned byte_count_of_one, more[7]; unsigned *uses; } *the_pools[256];
unsigned the_jobs;
HANDLE the_event;
__asm__(
    ".text\n.p2align 4\n"
    "the_emptying: .byte 0x48,0x83,0xEC,0x28,0x8B,0x05; .long the_jobs-.-4; .byte 0x85,0xC0,0x0F,0x85,0,0,0,0,0x8B,0x0D; .long the_table-.-4\n"
    ".byte 0x48,0x85,0xC9; int3\n"
    ".org the_emptying+0x22D, 0xCC; .byte 0x48,0x8B,0x0D; .long the_event-.-4; int3\n"
    ".p2align 4\n"
    "the_search: .byte 0x41,0x57,0x41,0x56,0x41,0x55,0x41,0x54,0x56,0x57,0x55,0x53,0x48,0x83,0xEC,0x28,0x4C,0x89,0xC6,0x49,0x89,0xD0,0x89,0xCF\n"
    ".byte 0x48,0x85,0xD2,0x0F,0x84; .long 1f-.-4; .byte 0x41,0x0F,0xB6,0x48,0x30,0x48,0x8D,0x05; .long the_pools-.-4; jmp 1f\n"
    ".org the_search+0x61, 0x90; .byte 0x44,0x8B,0x15; .long the_table-.-4\n"
    ".org the_search+0xA4, 0x90; .byte 0x48,0x8B,0x15; .long the_table+8-.-4\n"
    "1: mov 0x90(%rsp), %rax; add $0x28, %rsp; pop %rbx; pop %rbp; pop %rdi; pop %rsi; pop %r12; pop %r13; pop %r14; pop %r15; ret\n");
extern void the_emptying(void);
extern unsigned long long the_search(unsigned long long view, void *thing, void *drawn, unsigned long long, unsigned long long, unsigned long long, unsigned long long);

// A job as the game ends it: the last one wakes the one that waits.
static volatile long a_job_has_ended;
static DWORD WINAPI a_job(void *unused)
{
    Sleep(30);
    a_job_has_ended = 1;
    if (InterlockedExchangeAdd((volatile long *)&the_jobs, -1) == (long)0x80000001)
        SetEvent(the_event);
    return 0;
}

// Seen in the record of the sound: 70 calls that go back to here.
void asks_for_no_time(void) { for (int i = 0; i < 70; i++) Sleep(0); }

int things_are_found_and_the_table_is_emptied(void)
{
    static struct group groups[3];
    static unsigned char things[4][0x40];
    static unsigned uses[4] = {0, 0, 0x40000, 0};
    static struct pool pool;
    pool.begins = (unsigned long long)things, pool.byte_count_of_one = 0x40, pool.uses = uses;
    the_pools[3] = &pool, the_table.groups = groups, the_table.group_count = 2, the_table.thing_count = 1;
    for (int group = 0; group < 3; group++)
        for (int place = 0; place < 16; place++)
            groups[group].marks[place] = group == 2 ? 0x11 : 0x80;
    things[2][0x30] = things[1][0x30] = 3;
    unsigned name = 3u << 17 | 2 | (0x40000u << 5 & 0xffc00000), hash = name ^ name >> 16;
    hash *= 0x85ebca6b, hash ^= hash >> 13, hash *= 0xc2b2ae35, hash ^= hash >> 16;
    groups[hash >> 7 & 1].marks[5] = hash & 0x7f, groups[hash >> 7 & 1].places[5][0] = name;
    int found = the_search(1, things[2], 0, 0, 77, 0, 0) == 77, not_found = the_search(1, things[1], 0, 0, 77, 0, 0) == 0;
    // The event is set from before, which must not end the wait.
    the_event = CreateEventA(0, 0, 1, 0), the_jobs = 1;
    CloseHandle(CreateThread(0, 0, a_job, 0, 0, 0));
    the_emptying();
    int has_waited = a_job_has_ended;
    int is_empty = has_waited && the_table.thing_count == 0 && the_jobs == 0 && groups[2].marks[0] == 0x11 && groups[2].marks[15] == 0x11;
    for (int place = 0; place < 32; place++)
        is_empty &= groups[place / 16].marks[place % 16] == 0x80;
    return found && not_found && is_empty && the_search(1, things[2], 0, 0, 77, 0, 0) == 0;
}

// Functions that begin like those of the game that the host takes: each gives back its arguments
// from the registers the first instructions have saved, and the last one a constant.
__asm__(
    ".text\n.p2align 4\n"
    "the_look: push %r15; push %r14; push %rsi; push %rdi; mov %rcx, %rsi; mov %edx, %edi; lea (%rsi,%rdi), %rax; movl $9, 0x40(%rsi); pop %rdi; pop %rsi; pop %r14; pop %r15; ret\n"
    ".p2align 4\n"
    "the_view: push %r15; push %r14; push %rsi; push %rdi; push %rbx; mov 0x50(%rdx), %eax; add %rcx, %rax; pop %rbx; pop %rdi; pop %rsi; pop %r14; pop %r15; ret\n"
    ".p2align 4\n"
    "the_map: push %r15; push %r14; push %r13; push %r12; lea (%rcx,%rdx), %rax; add %r8, %rax; add %r9, %rax; pop %r12; pop %r13; pop %r14; pop %r15; ret\n"
    ".p2align 4\n"
    "the_density: vmovss 1f(%rip), %xmm0; vmulss 2f(%rip), %xmm0, %xmm0; ret\n"
    ".p2align 2\n1: .float 3.0\n2: .float 4.0\n");
extern unsigned long long the_look(void *block, unsigned kind), the_view(unsigned long long view, void *frame);
extern unsigned long long the_map(unsigned long long, unsigned long long, unsigned long long, unsigned long long);
extern float the_density(void);
// Answers with the name and its length, which is the fifth argument.
__asm__(".globl the_finding\nthe_finding: push %rsi; push %rdi; push %rbx; sub $0x60, %rsp; mov 0xa0(%rsp), %eax\n"
    "movl $0xc, (%r8); mov %eax, 4(%r8); mov %r9, 0x10(%r8); mov %rcx, 0x18(%r8); add $0x60, %rsp; pop %rbx; pop %rdi; pop %rsi; ret\n");
extern void the_finding(unsigned long long machine, unsigned long long domain, unsigned *answer, const char *name, unsigned length);

static int finds(const char *name, const char *found) {
    unsigned answer[8] = {0};
    the_finding(77, 0, answer, name, lstrlenA(name));
    return answer[1] == (unsigned)lstrlenA(found) && !memcmp(*(const char **)(answer + 4), found, answer[1]) && answer[6] == 77;
}

int functions_are_taken_and_go_on(void)
{
    static unsigned block[0x100 / 4], frame[0x60 / 4];
    static void *functions[5] = {the_look, the_view, the_map, the_density, the_finding};
    const volatile unsigned *(*take)(void **, float) = (void *)GetProcAddress(LoadLibraryA("trial_by_number.dll"), "TakeFunctionsOfTheTrial");
    if (!take) return 0;
    const volatile unsigned *count = take(functions, 0.5f);
    if (!count) return 0;
    frame[0x50 / 4] = 0x42480000;
    unsigned before = *count;
    int looks = the_look(block, 7) == (unsigned long long)block + 7 && block[0x40 / 4] == 9 && block[0] == 0 && block[0x8c / 4] == 0;
    int views = the_view(5, frame) == 0x42480005;
    int maps = the_map(1, 2, 3, 4) == 10 && the_map(5, 6, 7, 8) == 26 && *count == before + 2;
    return looks && views && maps && the_density() == 6.0f && finds("some.Class", "some.Class") && finds("host_look.Current", "host_look.Menu");
}
