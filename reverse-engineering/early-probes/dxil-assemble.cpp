// DXIL text to a container, with the assembler in D3DMetal's libdxcompiler (x86_64 only).
//   clang++ -arch x86_64 -std=c++17 -o dxil-assemble dxil-assemble.cpp ; DXC_LIB=... ./dxil-assemble in.ll out.dxil
#include <dlfcn.h>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <vector>
typedef int32_t HR;
struct GUID { uint32_t a; uint16_t b, c; uint8_t d[8]; };
struct Unk { virtual HR QI(const GUID &, void **) = 0; virtual uint32_t AddRef() = 0; virtual uint32_t Release() = 0; };
struct Blob : Unk { virtual void *Ptr() = 0; virtual size_t Size() = 0; };
struct Enc : Blob { virtual HR GetEncoding(int *k, uint32_t *c) = 0; };
struct Res : Unk { virtual HR Status(HR *) = 0; virtual HR Result(Blob **) = 0; virtual HR Errors(Blob **) = 0; };
struct Asm : Unk { virtual HR Assemble(Blob *, Res **) = 0; };
static const GUID CLSID = {0xd728db68, 0xf903, 0x4f80, {0x94, 0xcd, 0xdc, 0xcf, 0x76, 0xec, 0x71, 0x51}};
static const GUID IID = {0x091f7a26, 0x1c1f, 0x4948, {0x90, 0x4b, 0xe6, 0xe3, 0xa8, 0xa7, 0x71, 0xd5}};
struct Text final : Enc {
  std::vector<char> b;
  HR QI(const GUID &g, void **o) override { bool k = g.a == 0 || g.a == 0x8ba5fb08 || g.a == 0x7241d424; *o = k ? this : nullptr; return k ? 0 : (HR)0x80004002; }
  uint32_t AddRef() override { return 2; }
  uint32_t Release() override { return 1; }
  void *Ptr() override { return b.data(); }
  size_t Size() override { return b.size(); }
  HR GetEncoding(int *k, uint32_t *c) override { *k = 1; *c = 65001; return 0; }
};
int main(int n, char **v) {
  if (n != 3) return 2;
  void *d = dlopen(getenv("DXC_LIB") ?: "", RTLD_NOW);
  if (!d) { fprintf(stderr, "%s\n", dlerror()); return 1; }
  auto make = (HR(*)(const GUID &, const GUID &, void **))dlsym(d, "DxcCreateInstance");
  Asm *a = nullptr; HR h = make(CLSID, IID, (void **)&a);
  if (h || !a) { fprintf(stderr, "no assembler %x\n", h); return 1; }
  static Text t; FILE *f = fopen(v[1], "rb"); if (!f) return 1;
  char c[65536]; for (size_t k; (k = fread(c, 1, sizeof c, f));) t.b.insert(t.b.end(), c, c + k); fclose(f);
  Res *r = nullptr; h = a->Assemble(&t, &r); if (h || !r) { fprintf(stderr, "assemble %x\n", h); return 1; }
  HR s = 0; r->Status(&s); Blob *b = nullptr;
  if (s) { r->Errors(&b); fprintf(stderr, "%x %.*s\n", s, b ? (int)b->Size() : 0, b ? (char *)b->Ptr() : ""); return 1; }
  r->Result(&b); f = fopen(v[2], "wb"); fwrite(b->Ptr(), 1, b->Size(), f); fclose(f); printf("%s %zu\n", v[2], b->Size()); return 0;
}
