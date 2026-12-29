// check.cpp: checks sga_abi.h against the exe: every slot and hook must hash to the stored value.
// clang++ -std=c++17 -Ilayer layer/check.cpp -o /tmp/check && /tmp/check game_scarlett_master.original.exe
#include "sga_abi.h"
#include <cstdio>
#include <vector>
using namespace sga_abi;
int main(int, char **v) { FILE *f = fopen(v[1], "rb"); auto rd = [&](uint32_t rva) { uint8_t b[32] = {}; fseek(f, rva - 0x1000 + 0x400, SEEK_SET); if (fread(b, 1, 32, f) != 32) puts("short read"); return code_hash(b); };
  int bad = 0, n = 0; for (auto &s : kSlots) { bad += rd(s.graphics) != s.graphics_hash; bad += rd(s.async) != s.async_hash; n += 2; } for (auto &h : kHooks) { if (rd(h.rva) != h.hash) { bad++; puts(h.name); } n++; }
  int same = 0; for (auto &s : kSlots) same += s.graphics == s.async; printf("%d checked, %d bad; %d of %u slots share code between the two tables; states %zu\n", n, bad, same, kSlotCount, sizeof(kStates) / sizeof(State)); return bad != 0; }
