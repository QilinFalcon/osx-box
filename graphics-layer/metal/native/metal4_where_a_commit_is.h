// Where the encoding of a commit is: written as it goes into words of whoever asked for the
// commit, so that a fault inside the native code, which Wine hands back to the caller as a
// status with the native stack gone, can still be said by the piece, the command and the
// handle it was at (src/native_library.rs, `a_fault_in_a_commit`). A few stores a command.
#pragma once
#include <stddef.h>
#include <stdint.h>

typedef struct SeamsWhereACommitIs {
    // The piece being encoded, counted from 1; 0 before the first; one more than there are
    // pieces: all are encoded and the command buffer is being committed to the queue.
    uint64_t work;
    // Of that piece: the word its command begins at, counted behind the list's header and
    // from 1 (0: at no command yet), and the command's kind (src/words.rs).
    uint64_t word, command;
    // The last handle looked up for that command; 0: none yet.
    uint64_t handle;
} SeamsWhereACommitIs;

// Of the thread that encodes; NULL where nobody asked. One definition for all files.
__attribute__((weak)) _Thread_local SeamsWhereACommitIs *seamsWhereACommitIs;

static inline void seamsNoteAPiece(uint64_t work) {
    if (seamsWhereACommitIs) *seamsWhereACommitIs = (SeamsWhereACommitIs){.work = work};
}

static inline void seamsNoteACommand(size_t word, uint64_t kind) {
    if (!seamsWhereACommitIs) return;
    seamsWhereACommitIs->word = word + 1;
    seamsWhereACommitIs->command = kind;
    seamsWhereACommitIs->handle = 0;
}

static inline void seamsNoteAHandle(uint64_t handle) {
    if (seamsWhereACommitIs) seamsWhereACommitIs->handle = handle;
}
