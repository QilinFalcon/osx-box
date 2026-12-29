// Made by work/sgaheader.js. Do not edit.
// Addresses, offsets and tables of rage::sga for one build only: SHA-256 e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993.
// Meanings and proof: SGA-LAYER-SPEC.md.
#pragma once
#include <cstddef>
#include <cstdint>
namespace sga_abi {
inline constexpr char kExeSha256[] = "e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993";
inline constexpr uint32_t kSlotCount = 95;
inline constexpr uint32_t kGraphicsTable = 0x061ED2C0; // context type 1 or 2
inline constexpr uint32_t kAsyncTable = 0x061ECFC0;    // context type 0
inline constexpr uint32_t kInterfaceObjects = 0x075E7EC0; // [context_slot], 16 bytes: table, context

// The first 32 bytes of a function, as FNV-1a 64. Check all before hooking.
constexpr uint64_t code_hash(const uint8_t *p) { uint64_t h = 0xCBF29CE484222325ull; for (int i = 0; i < 32; ++i) h = (h ^ p[i]) * 0x100000001B3ull; return h; }

struct Slot { uint32_t graphics, async; uint64_t graphics_hash, async_hash; };
inline constexpr Slot kSlots[kSlotCount] = {
  /*  0 */ {0x00657C10, 0x00657C10, 0xDC6E5D68E08F4BBFull, 0xDC6E5D68E08F4BBFull}, // destructor
  /*  1 */ {0x02490D90, 0x02492110, 0x034D8DF91C270785ull, 0xCE105A40AFE4CB9Eull}, // try to allocate (size, alignment) from the current upload page only (0x144D9D9A0); null when it does not fit
  /*  2 */ {0x00494850, 0x02492120, 0x994903B5D76E4B8Bull, 0xB60C134B458BA6E4ull}, // upload memory: 0x144D9F400, 0x144D9F3E0, 0x144D9F420 (three variants of allocate)
  /*  3 */ {0x02490DA0, 0x02492130, 0xDA439CF3E801AB87ull, 0x5407D48AA575591Dull}, // upload memory: 0x144D9F400, 0x144D9F3E0, 0x144D9F420 (three variants of allocate)
  /*  4 */ {0x00494840, 0x00494840, 0xAD98F4523EC90F82ull, 0xAD98F4523EC90F82ull}, // upload memory: 0x144D9F400, 0x144D9F3E0, 0x144D9F420 (three variants of allocate)
  /*  5 */ {0x00A21BE0, 0x00A21BE0, 0x0A6E149CC55AACA2ull, 0x0A6E149CC55AACA2ull}, // tie an upload block to this context by address (0x144DA9F50)
  /*  6 */ {0x02490DB0, 0x02492140, 0xC341D34A4FBAB3FFull, 0x3157E9E4CFE218B7ull}, // "is this list big enough to split?" (0x144E88F60)
  /*  7 */ {0x02490DC0, 0x02492150, 0xA7435D95C0772C46ull, 0xA7435D95C0772C46ull}, // split: wait for open locks, then submit what is recorded and go on in a new list (0x140056CB0)
  /*  8 */ {0x02490E00, 0x02492190, 0x871E9E0932D024D0ull, 0xF01C0CBF689D578Full}, // turn automatic splitting off or on (counter in bits 26-27 of the word at context +0x12198). Off while a pass must stay in one list
  /*  9 */ {0x055ACF30, 0x02492270, 0x7580E9E1808F9824ull, 0x72AEF3EB1128986Bull}, // state tracking on or off (context +0x1220C)
  /* 10 */ {0x02490EE0, 0x02492280, 0x7642E40AF924B9E9ull, 0xAF5204503D78ABFCull}, // bind or clear a ready-made descriptor table for one bank: heap base 0x1475E73B0 + offset at object +0x10, kept at context +0x32160 (0x144FA8620). The 
  /* 11 */ {0x02490F00, 0x024922A0, 0xD3C3B8F9FE3ADC0Full, 0xECA97CC3B647D794ull}, // bind or clear a ready-made descriptor table for one bank: heap base 0x1475E73B0 + offset at object +0x10, kept at context +0x32160 (0x144FA8620). The 
  /* 12 */ {0x05161CF0, 0x05161CF0, 0x9DFB831B6B38CFBFull, 0x9DFB831B6B38CFBFull}, // bind program
  /* 13 */ {0x01F79160, 0x00AA3300, 0xB17A4E46FC5B0165ull, 0xE64F95CE69836139ull}, // root constants: any number, 4, 3, 2, 1 values. Compared first; unchanged values cost nothing
  /* 14 */ {0x0005A8F0, 0x04E96540, 0x70978843E3A5693Full, 0x4A7F295D5DC5DBDCull}, // root constants: any number, 4, 3, 2, 1 values. Compared first; unchanged values cost nothing
  /* 15 */ {0x02490F10, 0x01F79470, 0x223BD6CB4C5D1A4Dull, 0x223BD6CB4C5D1A4Dull}, // root constants: any number, 4, 3, 2, 1 values. Compared first; unchanged values cost nothing
  /* 16 */ {0x00056C20, 0x00129A30, 0x61787A90A1A8E34Cull, 0x61787A90A1A8E34Cull}, // root constants: any number, 4, 3, 2, 1 values. Compared first; unchanged values cost nothing
  /* 17 */ {0x00D69F40, 0x054BACB0, 0x2EB6D392714565D8ull, 0xAF5419EEB4E107FEull}, // root constants: any number, 4, 3, 2, 1 values. Compared first; unchanged values cost nothing
  /* 18 */ {0x05161C50, 0x05161C50, 0x987BA9A490B3FF81ull, 0x987BA9A490B3FF81ull}, // bind a writable view (category B, shadow array +0x39C0), only when it changes
  /* 19 */ {0x054B6400, 0x01F794A0, 0xC62DB1BD19DBB2D7ull, 0xEB6687EFA3867BC4ull}, // bind or clear buffers and views in one bank. 19 to 21: category C; 39, 40: category A (from an object with the view inside)
  /* 20 */ {0x02490F40, 0x024922B0, 0xC62DB1BD19DBB2D7ull, 0xC62DB1BD19DBB2D7ull}, // bind or clear buffers and views in one bank. 19 to 21: category C; 39, 40: category A (from an object with the view inside)
  /* 21 */ {0x00536A10, 0x0528EC20, 0x9B509BFAFA8D4B1Full, 0x9B509BFAFA8D4B1Full}, // bind or clear buffers and views in one bank. 19 to 21: category C; 39, 40: category A (from an object with the view inside)
  /* 22 */ {0x02490FA0, 0x02492310, 0x8FE71BD62957A6C7ull, 0x8FE71BD62957A6C7ull}, // constants from memory: copy the data to upload memory and bind it. 22 fills through a callback, 24 defers the descriptor
  /* 23 */ {0x04E897D0, 0x04E321D0, 0x5470349836B0A92Full, 0x5470349836B0A92Full}, // constants from memory: copy the data to upload memory and bind it. 22 fills through a callback, 24 defers the descriptor
  /* 24 */ {0x01F79170, 0x05EB2BE0, 0x5470349836B0A92Full, 0x5470349836B0A92Full}, // constants from memory: copy the data to upload memory and bind it. 22 fills through a callback, 24 defers the descriptor
  /* 25 */ {0x056D09C0, 0x04FD70C0, 0x7FF4E714AC6E6709ull, 0x7FF4E714AC6E6709ull}, // bind or clear a read-only view
  /* 26 */ {0x052DFF90, 0x052DFF30, 0xFF2ADC0F85BE5D21ull, 0xFF2ADC0F85BE5D21ull}, // bind or clear a read-only view
  /* 27 */ {0x02491000, 0x02492370, 0x11427B6F8951C693ull, 0x11427B6F8951C693ull}, // read-only data from memory (upload + view), with element size or format: 27 to 29 general, 30, 31, 34 structured, 32, 35 raw (format 0x27), 33, 36 wit
  /* 28 */ {0x02491060, 0x024923D0, 0xD27CBDFCCB6F7B34ull, 0xD27CBDFCCB6F7B34ull}, // read-only data from memory (upload + view), with element size or format: 27 to 29 general, 30, 31, 34 structured, 32, 35 raw (format 0x27), 33, 36 wit
  /* 29 */ {0x024910D0, 0x02492440, 0x11427B6F8951C693ull, 0x11427B6F8951C693ull}, // read-only data from memory (upload + view), with element size or format: 27 to 29 general, 30, 31, 34 structured, 32, 35 raw (format 0x27), 33, 36 wit
  /* 30 */ {0x01F791C0, 0x0555EC00, 0x49CFB95D8D0A06F9ull, 0x49CFB95D8D0A06F9ull}, // read-only data from memory (upload + view), with element size or format: 27 to 29 general, 30, 31, 34 structured, 32, 35 raw (format 0x27), 33, 36 wit
  /* 31 */ {0x01F79210, 0x01F79500, 0x79602533CDDA6F60ull, 0xC209C8324356AFE4ull}, // read-only data from memory (upload + view), with element size or format: 27 to 29 general, 30, 31, 34 structured, 32, 35 raw (format 0x27), 33, 36 wit
  /* 32 */ {0x02491130, 0x024924A0, 0xB08F9EF21DE013BAull, 0xB08F9EF21DE013BAull}, // read-only data from memory (upload + view), with element size or format: 27 to 29 general, 30, 31, 34 structured, 32, 35 raw (format 0x27), 33, 36 wit
  /* 33 */ {0x02491180, 0x024924F0, 0x2C52ADC9A9F09BAEull, 0x2C52ADC9A9F09BAEull}, // read-only data from memory (upload + view), with element size or format: 27 to 29 general, 30, 31, 34 structured, 32, 35 raw (format 0x27), 33, 36 wit
  /* 34 */ {0x0534B7E0, 0x04E32220, 0x49CFB95D8D0A06F9ull, 0x49CFB95D8D0A06F9ull}, // read-only data from memory (upload + view), with element size or format: 27 to 29 general, 30, 31, 34 structured, 32, 35 raw (format 0x27), 33, 36 wit
  /* 35 */ {0x024911D0, 0x02492540, 0xB08F9EF21DE013BAull, 0xB08F9EF21DE013BAull}, // read-only data from memory (upload + view), with element size or format: 27 to 29 general, 30, 31, 34 structured, 32, 35 raw (format 0x27), 33, 36 wit
  /* 36 */ {0x02491220, 0x01F79530, 0x2C52ADC9A9F09BAEull, 0x2C52ADC9A9F09BAEull}, // read-only data from memory (upload + view), with element size or format: 27 to 29 general, 30, 31, 34 structured, 32, 35 raw (format 0x27), 33, 36 wit
  /* 37 */ {0x00487810, 0x05CABEC0, 0xBC4830F73D428543ull, 0xBC4830F73D428543ull}, // bind raw GPU memory with an element count; the view is made at the draw (37 constants, 38 read-only)
  /* 38 */ {0x004877B0, 0x05EB2C30, 0xD7678B7709ACBF04ull, 0xD7678B7709ACBF04ull}, // bind raw GPU memory with an element count; the view is made at the draw (37 constants, 38 read-only)
  /* 39 */ {0x00A33470, 0x05161C90, 0xA9AB3197CC1B63BAull, 0xA9AB3197CC1B63BAull}, // bind or clear buffers and views in one bank. 19 to 21: category C; 39, 40: category A (from an object with the view inside)
  /* 40 */ {0x00A333A0, 0x051FB620, 0x21FAABCEC6E99F07ull, 0x21FAABCEC6E99F07ull}, // bind or clear buffers and views in one bank. 19 to 21: category C; 39, 40: category A (from an object with the view inside)
  /* 41 */ {0x01F79240, 0x00051E80, 0x25B444285F7D4471ull, 0x25B444285F7D4471ull}, // bind or clear a read-only view
  /* 42 */ {0x02491270, 0x02492590, 0x11C43DA80E97F172ull, 0x77AE45B9B7EBB23Full}, // not a dispatch. If the object given has no ready flag (0x142490CF0: byte at +8 of the object at +8): mark the list as used and split it if it is big. 
  /* 43 */ {0x024912F0, 0x02492610, 0x8CE103B2E2D65EECull, 0xE7AC88598BA43A7Dull}, // not a dispatch. If the object given has no ready flag (0x142490CF0: byte at +8 of the object at +8): mark the list as used and split it if it is big. 
  /* 44 */ {0x00056BA0, 0x002951A0, 0xC5893A4C6B95ADD4ull, 0xD926BFB2B2A57E38ull}, // Dispatch, indirect dispatch
  /* 45 */ {0x00B1F9C0, 0x00487730, 0x0E1E561F2B923A51ull, 0x1AAE9187EB10C2E5ull}, // Dispatch, indirect dispatch
  /* 46 */ {0x02491380, 0x024926A0, 0xD7AD40CA4E638022ull, 0xD7AD40CA4E638022ull}, // barrier on the one shared GPU buffer (global object 0x1475DF0E8): from state, to state. The caller names no resource. Merged by OR into one pending re
  /* 47 */ {0x024913C0, 0x024926E0, 0x8161BF5240044E20ull, 0x38A5D55DFF654367ull}, // change state, with queue option: by read view, by target view, whole resource, explicit part
  /* 48 */ {0x02491440, 0x02492760, 0x840BBB27252605A0ull, 0x3B4FD132E486FAE7ull}, // change state, with queue option: by read view, by target view, whole resource, explicit part
  /* 49 */ {0x024914C0, 0x024927E0, 0xA39585ED6D56E2CFull, 0x80C9FCFFE0418546ull}, // change state, with queue option: by read view, by target view, whole resource, explicit part
  /* 50 */ {0x02491540, 0x02492860, 0x80351F67F5F38645ull, 0x80351F67F5F38645ull}, // change state, with queue option: by read view, by target view, whole resource, explicit part
  /* 51 */ {0x01F792A0, 0x01F79580, 0xE59BB641125329B4ull, 0xE59BB641125329B4ull}, // barrier on the one shared GPU buffer (global object 0x1475DF0E8): from state, to state. The caller names no resource. Merged by OR into one pending re
  /* 52 */ {0x05425770, 0x04FD89C0, 0xB34D6AF986E37015ull, 0xF2458DC8E9390342ull}, // the same four, for the current queue
  /* 53 */ {0x00501E30, 0x052DFFF0, 0x217F9E2F7F4AA783ull, 0xF2458DC8E9390342ull}, // the same four, for the current queue
  /* 54 */ {0x00A33400, 0x04FD7120, 0x68C55AE227A6DE21ull, 0x204CB6356CCE8847ull}, // the same four, for the current queue
  /* 55 */ {0x024915D0, 0x024928F0, 0xAB280888214F2CC8ull, 0xAB280888214F2CC8ull}, // the same four, for the current queue
  /* 56 */ {0x02491660, 0x02492980, 0x0BBD830D30EFB10Cull, 0x0BBD830D30EFB10Cull}, // barrier on the one shared GPU buffer (global object 0x1475DF0E8): from state, to state. The caller names no resource. Merged by OR into one pending re
  /* 57 */ {0x02491690, 0x024929B0, 0x92833AB757753EEAull, 0x3F4CA7C2807ACDC6ull}, // the same eight, but always emit: orders two writers even if the state does not change
  /* 58 */ {0x02491710, 0x02492A30, 0x988985E277414C67ull, 0x41F6A397659C8546ull}, // the same eight, but always emit: orders two writers even if the state does not change
  /* 59 */ {0x02491790, 0x02492AB0, 0x7C54AD1199FA2AE5ull, 0xFC831AEFCA4ED9E1ull}, // the same eight, but always emit: orders two writers even if the state does not change
  /* 60 */ {0x02491810, 0x02492B30, 0x80351F67F5F38645ull, 0x80351F67F5F38645ull}, // the same eight, but always emit: orders two writers even if the state does not change
  /* 61 */ {0x02491660, 0x01F795B0, 0x0BBD830D30EFB10Cull, 0xFDA9A966063EF06Cull}, // barrier on the one shared GPU buffer (global object 0x1475DF0E8): from state, to state. The caller names no resource. Merged by OR into one pending re
  /* 62 */ {0x05425F50, 0x05161E80, 0x6567C04F85B73EC2ull, 0xC93E57A0771A3C84ull}, // the same eight, but always emit: orders two writers even if the state does not change
  /* 63 */ {0x0005AAB0, 0x00A74F50, 0x664DB38F63F2D54Eull, 0x03A6D972C7622807ull}, // the same eight, but always emit: orders two writers even if the state does not change
  /* 64 */ {0x01F792D0, 0x04FFD2D0, 0xCFA2C8A96275A46Eull, 0x4BE8A3B6E8A3700Bull}, // the same eight, but always emit: orders two writers even if the state does not change
  /* 65 */ {0x024918A0, 0x01F795E0, 0xAB280888214F2CC8ull, 0xF40BED264DC7B2F2ull}, // the same eight, but always emit: orders two writers even if the state does not change
  /* 66 */ {0x02491930, 0x02492BC0, 0x9196E770D73E9CF0ull, 0x9196E770D73E9CF0ull}, // the same shared-buffer barrier (section 26): old state and new state, no resource given; queue flags from the object's queue type at +0x49 (0x14003655
  /* 67 */ {0x024919D0, 0x02492C60, 0x36F015AEE47328ADull, 0x36F015AEE47328ADull}, // hand a resource to another queue (the other context's type at +0x49), 0x141F78090
  /* 68 */ {0x02491A90, 0x02492D20, 0x36F015AEE47328ADull, 0x36F015AEE47328ADull}, // hand a resource to another queue (the other context's type at +0x49), 0x141F78090
  /* 69 */ {0x02491B50, 0x02492DE0, 0xD22FB5384A6FE746ull, 0xCF09C5CAFC8F271Full}, // hand a resource to another queue (the other context's type at +0x49), 0x141F78090
  /* 70 */ {0x02491BF0, 0x05CABF20, 0x7EFD95E31DFECA0Cull, 0x19DDD314FDB7CBBBull}, // hand a resource to another queue (the other context's type at +0x49), 0x141F78090
  /* 71 */ {0x02491C90, 0x006CE360, 0x2AB5CC657C3BCA79ull, 0xBE11474774610421ull}, // signal for another queue : writes a 64-bit value from the GPU (0x145378BF0 -> 0x1406C6630), object linked into the list's chain at context +0x12770
  /* 72 */ {0x02491C90, 0x006CE360, 0x2AB5CC657C3BCA79ull, 0xBE11474774610421ull}, // signal for another queue : writes a 64-bit value from the GPU (0x145378BF0 -> 0x1406C6630), object linked into the list's chain at context +0x12770
  /* 73 */ {0x02491CF0, 0x00056F20, 0x792BFC25A80B0FD5ull, 0xBE1DB6B34F66256Full}, // wait for another queue : GPU wait on that value (0x144E39E60 -> 0x140035D60 -> 0x142484AD0), same chain. The object's +0x20 is swapped atomically: 1 =
  /* 74 */ {0x02491CF0, 0x00056F20, 0x792BFC25A80B0FD5ull, 0xBE1DB6B34F66256Full}, // wait for another queue : GPU wait on that value (0x144E39E60 -> 0x140035D60 -> 0x142484AD0), same chain. The object's +0x20 is swapped atomically: 1 =
  /* 75 */ {0x00004380, 0x00004380, 0xF5080FB3D208BB80ull, 0xF5080FB3D208BB80ull}, // nothing
  /* 76 */ {0x02491D50, 0x02492E80, 0x2BE3AF8AF4D0C389ull, 0x28615CD9B7FFEEC7ull}, // take over a resource from another queue : 0x144DA9B00 sets the wanted state (flags given + 0x100, + 0x40 when the last argument asks) on the resource'
  /* 77 */ {0x02491E00, 0x02492EF0, 0xAC3FB2E64B73435Dull, 0xE6FE04F7857A6514ull}, // take over a resource from another queue : 0x144DA9B00 sets the wanted state (flags given + 0x100, + 0x40 when the last argument asks) on the resource'
  /* 78 */ {0x02491EB0, 0x02492F60, 0xA15C5B9BAF086BD2ull, 0xD7BD643D11DEDC48ull}, // take over a resource from another queue : 0x144DA9B00 sets the wanted state (flags given + 0x100, + 0x40 when the last argument asks) on the resource'
  /* 79 */ {0x02491F40, 0x05EB2C90, 0xC06CB69BAFD66876ull, 0xC1E408430A7AA458ull}, // take over a resource from another queue : 0x144DA9B00 sets the wanted state (flags given + 0x100, + 0x40 when the last argument asks) on the resource'
  /* 80 */ {0x05456120, 0x00AA3BF0, 0xBF568E91767C4400ull, 0x12BB60CDC6D0B126ull}, // "make readable in shaders": state 1 for the compute queue
  /* 81 */ {0x05425EC0, 0x0081C990, 0x3CE5E1ED548E7603ull, 0xE49D043F1965B7C9ull}, // "make readable in shaders": state 1 for the compute queue
  /* 82 */ {0x0093DA50, 0x0555EC50, 0xE7F1E0823C1CC91Cull, 0xDDF84424C7B8FC09ull}, // "make readable in shaders": state 1 for the compute queue
  /* 83 */ {0x05425EC0, 0x00BA13A0, 0x3CE5E1ED548E7603ull, 0xF68C634D425A04F5ull}, // "make readable in shaders": state 1 for the compute queue
  /* 84 */ {0x05425720, 0x02492FC0, 0x36C229DFA764D873ull, 0x43A9699713EED46Dull}, // "make readable in shaders": state 1 for the compute queue
  /* 85 */ {0x01F79340, 0x00AA3BF0, 0x518073B0F2C2E8EBull, 0x12BB60CDC6D0B126ull}, // "make readable in shaders": state 1 for the compute queue
  /* 86 */ {0x02491FF0, 0x02493010, 0x70ED9D8EE54D5906ull, 0x70ED9D8EE54D5906ull}, // "make writable": state 5, always emit
  /* 87 */ {0x01F79390, 0x02493080, 0xA856562BFDA9AA31ull, 0x2E86706736BA6B68ull}, // "make writable": state 5, always emit
  /* 88 */ {0x01F79400, 0x024930F0, 0x9050126E145237D8ull, 0x9050126E145237D8ull}, // "make writable": state 5, always emit
  /* 89 */ {0x05425820, 0x05487AE0, 0x406B32128B8C308Cull, 0x8E53F9F43F89258Dull}, // "make writable": state 5, always emit
  /* 90 */ {0x02492060, 0x00004380, 0xA50909A9406B7912ull, 0xF5080FB3D208BB80ull}, // copy a whole resource (first argument is the target [L]): fills two "everything" ranges and calls the copy function 0x1452DD400
  /* 91 */ {0x00071CD0, 0x02493160, 0x7F346868088D1D6Full, 0x0BECDF8BA0C5F3C0ull}, // pass marker
  /* 92 */ {0x024920E0, 0x002A1AD0, 0x58340F98D6276184ull, 0xFCB605925159C629ull}, // acceleration structure build, copy, rehydrate
  /* 93 */ {0x024920F0, 0x00BD9680, 0x3D55030D8E90AFC5ull, 0x29A3EA7895098AD0ull}, // acceleration structure build, copy, rehydrate
  /* 94 */ {0x02492100, 0x003B3C30, 0xC2C8FFF75AEE8772ull, 0xE19834BB3C1E95DBull}, // acceleration structure build, copy, rehydrate
};

// Direct calls outside the tables.
struct Hook { const char *name; uint32_t rva; uint64_t hash; };
inline constexpr Hook kHooks[] = {
  {"table_fill", 0x04D9EFC0, 0x926C80D00FB2A9EAull}, // context, layout, place in the descriptor heap
  {"async_table_fill", 0x04EEC8D0, 0x2E1498A2647B3D0Eull}, // the same
  {"join_notes", 0x02474F80, 0x2601001CA8645FAFull}, // note chain; runs in the fix-up context
  {"first_use_note", 0x04DBD700, 0xC3D1A079F9B25685ull}, // context, flag, resource, range, state
  {"state_request", 0x04DBD6C0, 0xAE1C5B581F3A5E57ull}, // context, flag, resource, range, state, flag
  {"async_state_request", 0x05464120, 0xD4DD7CBF6E73AB4Bull}, // context, flag, resource, range, state
  {"async_barrier_build", 0x04DC0070, 0x8FD086A61E6BADC1ull}, // same rules as barrier_build
  {"breadcrumb_write", 0x04ED4670, 0x0C9AF57F061AF20Dull}, // graphics; write32 marker
  {"async_queue_wait", 0x0248FF40, 0xC2AE950256223744ull},
  {"async_barriers_send", 0x04DA61B0, 0xF36179D02353DB1Aull}, // barrier block
  {"async_ray_build", 0x00FE4E50, 0xC65471BA0775F78Aull}, // slot 92 ends here
  {"async_ray_copy", 0x00BD96A0, 0x8D7B4881A643398Bull}, // slot 93 ends here
  {"async_ray_rehydrate", 0x00EA6C60, 0xBE235ADF1E21A5E7ull}, // slot 94 ends here
  {"draw_flush", 0x00032520, 0xEABB55189AC10257ull}, // context, dirty mask
  {"draw_flush_arguments", 0x00032130, 0x2B52E98A1C813FA0ull}, // root arguments only
  {"draw_a", 0x000BFA70, 0x83B4D577BAE79254ull},
  {"draw_b", 0x00274750, 0xB883F04A662C38A5ull},
  {"draw_c", 0x0248CE00, 0xCB2F267E52B97347ull},
  {"draw_mesh", 0x0555E640, 0x06A257433EF8EE38ull},
  {"draw_indirect_a", 0x0248D000, 0x546C1548F9E16E13ull},
  {"draw_indirect_b", 0x0248D1B0, 0xFB1595EF4CFBF343ull},
  {"draw_indexed_indirect_a", 0x0248D350, 0x546C1548F9E16E13ull},
  {"draw_indexed_indirect_b", 0x0248D500, 0xFB1595EF4CFBF343ull},
  {"draw_mesh_indirect_a", 0x04E33E10, 0x546C1548F9E16E13ull},
  {"draw_mesh_indirect_b", 0x0555E800, 0xFB1595EF4CFBF343ull},
  {"dispatch", 0x00056A20, 0x2651CCD88C4953E7ull},
  {"dispatch_indirect_a", 0x0248CA90, 0x546C1948F9E174DFull},
  {"dispatch_indirect_b", 0x0248CBE0, 0x0B9CAF905CC2599Dull},
  {"compute_flush", 0x0248C2A0, 0x96BF4BCC065D21A2ull},
  {"async_dispatch", 0x0013E340, 0x89A9C8255C2FF8C7ull},
  {"async_dispatch_indirect_a", 0x00094360, 0x3482EFF7E33B592Full},
  {"async_dispatch_indirect_b", 0x0248CD20, 0xCFD589A46ECFF205ull},
  {"async_compute_flush", 0x0248C6B0, 0x33F583A896A98BAAull},
  {"last_state_note", 0x04DBE2F0, 0xDDC440913B14C1AFull}, // context, resource, range, state; type 2 lists only
  {"list_close", 0x00007270, 0xBB3CCABE59A6EC33ull}, // barrier block; graphics lists
  {"list_open", 0x00188430, 0x5270AFD13AF5485Aull}, // barrier block; graphics lists
  {"list_finish", 0x00057300, 0x01DC226880ED1C3Cull}, // barrier block, queue packet, fix-up context
  {"clear", 0x050A5EB0, 0xCF2097B0A45198D2ull}, // bound targets, not a texture
  {"copy", 0x052DD400, 0x1EBA991F31657DBCull}, // all copies; adds 0x12780 to the context and jumps to the next one
  {"copy_body", 0x004F4210, 0xC032345BE1FDBA31ull}, // context + 0x12780, target, source
  {"query_write", 0x02482AE0, 0x57F494EE168C514Bull}, // context, set, index
  {"query_resolve", 0x02484330, 0x0D0858AE8B66CB25ull},
  {"ray_build", 0x02490110, 0xC65471BA0775F78Aull},
  {"ray_copy", 0x024908F0, 0xC4A3D1A7C81C8CB8ull},
  {"ray_rehydrate", 0x02490A20, 0xBE235ADF1E21A5E7ull},
  {"barriers_send", 0x000320E0, 0x95BE773523ABC5A7ull}, // pending groups
  {"barrier_build", 0x04DBF3C0, 0x42D5A50CA7FEBE3Full},
  {"resolve_first_use", 0x002A42D0, 0x58A0878AAEC63A43ull}, // joins lists
  {"queue_wait", 0x02484AD0, 0x3693EF020659ECD4ull},
  {"queue_signal", 0x006C6630, 0xB50F8E89349A9343ull},
  {"list_reset", 0x02474CC0, 0x43171B765180106Bull},
  {"buffer_create", 0x0006DC20, 0xD14B0B3A29DDC174ull}, // buffer, data
  {"texture_create", 0x0193DE10, 0xF140EB22C28701D3ull}, // texture, data
  {"pipeline_derive", 0x02479F40, 0xBE93B13D0A900E91ull},
};

// Offsets in the graphics context.
namespace ctx {
inline constexpr size_t context_index = 0x12300;
inline constexpr size_t context_slot = 0x12190;
inline constexpr size_t recording_stamp = 0x12194;
inline constexpr size_t split_word = 0x12198;
inline constexpr size_t tracking_on = 0x1220C;
inline constexpr size_t context_type = 0x12295;
inline constexpr size_t views_a = 0x40;
inline constexpr size_t views_b = 0x39C0;
inline constexpr size_t views_c = 0x5540;
inline constexpr size_t extra_a_u16 = 0x6200;
inline constexpr size_t extra_c_u16 = 0x70C0;
inline constexpr size_t pipeline_state = 0x12320;
inline constexpr size_t pipeline_ready = 0x12330;
inline constexpr size_t stencil_reference = 0x12368;
inline constexpr size_t depth_bias = 0x12370;
inline constexpr size_t primitive_type = 0x1237D;
inline constexpr size_t target_formats = 0x12410;
inline constexpr size_t vertex_buffers = 0x12420;
inline constexpr size_t vertex_buffer_count = 0x12530;
inline constexpr size_t index_buffer = 0x12638;
inline constexpr size_t colour_views = 0x12640;
inline constexpr size_t depth_view = 0x12680;
inline constexpr size_t depth_read_only = 0x12688;
inline constexpr size_t first_use_tail = 0x12760;
inline constexpr size_t queue_sync_chain = 0x12770;
inline constexpr size_t list = 0x127C8;
inline constexpr size_t upload_cursor = 0x12810;
inline constexpr size_t upload_left = 0x12818;
inline constexpr size_t barrier_groups = 0x12820;
inline constexpr size_t barrier_group_count = 0x2D920;
inline constexpr size_t global_barrier = 0x2D930;
} // namespace ctx

// Resource states as D3D12 enhanced barrier values. Index 1 is the second plane (stencil); for state 2, sync, it is a graphics queue.
struct State { uint32_t sync[2], access[2], layout[2]; };
inline constexpr State kStates[] = {
  /* 0x00 */ {{0x1u, 0x1u}, {0x0u, 0x0u}, {0x0u, 0x0u}},
  /* 0x01 */ {{0x1000u, 0x1000u}, {0x80u, 0x80u}, {0x6u, 0x6u}},
  /* 0x02 */ {{0x80u, 0x88u}, {0x80u, 0x80u}, {0x6u, 0x6u}},
  /* 0x03 */ {{0x1u, 0x1u}, {0x0u, 0x0u}, {0x0u, 0x0u}},
  /* 0x04 */ {{0x1u, 0x1u}, {0x0u, 0x0u}, {0x0u, 0x0u}},
  /* 0x05 */ {{0x1000u, 0x1000u}, {0x10u, 0x10u}, {0x3u, 0x3u}},
  /* 0x06 */ {{0x800u, 0x800u}, {0x200u, 0x200u}, {0x0u, 0x0u}},
  /* 0x07 */ {{0x1000u, 0x1000u}, {0x2u, 0x2u}, {0x0u, 0x0u}},
  /* 0x08 */ {{0x4u, 0x4u}, {0x4u, 0x4u}, {0x0u, 0x0u}},
  /* 0x09 */ {{0x8u, 0x8u}, {0x1u, 0x1u}, {0x0u, 0x0u}},
  /* 0x0a */ {{0x1004u, 0x1004u}, {0x84u, 0x84u}, {0x0u, 0x0u}},
  /* 0x0b */ {{0x1000u, 0x1000u}, {0x81u, 0x81u}, {0x0u, 0x0u}},
  /* 0x0c */ {{0x1u, 0x1u}, {0x0u, 0x0u}, {0x0u, 0x0u}},
  /* 0x0d */ {{0x1u, 0x1u}, {0x0u, 0x0u}, {0x0u, 0x0u}},
  /* 0x0e */ {{0x40u, 0x40u}, {0x8u, 0x8u}, {0x2u, 0x2u}},
  /* 0x0f */ {{0x20u, 0x20u}, {0x20u, 0x20u}, {0x4u, 0x4u}},
  /* 0x10 */ {{0x20u, 0x20u}, {0x40u, 0x40u}, {0x5u, 0x5u}},
  /* 0x11 */ {{0x20u, 0x20u}, {0x40u, 0x20u}, {0x5u, 0x4u}},
  /* 0x12 */ {{0x20u, 0x20u}, {0x20u, 0x40u}, {0x4u, 0x5u}},
  /* 0x13 */ {{0x1020u, 0x1020u}, {0xc0u, 0xc0u}, {0x13u, 0x13u}},
  /* 0x14 */ {{0x1000u, 0x20u}, {0xc0u, 0x20u}, {0x13u, 0x4u}},
  /* 0x15 */ {{0x20u, 0x1000u}, {0x20u, 0xc0u}, {0x4u, 0x13u}},
  /* 0x16 */ {{0x0u, 0x0u}, {0x80000000u, 0x80000000u}, {0x1fu, 0x1fu}},
  /* 0x17 */ {{0x10u, 0x10u}, {0x10000u, 0x10000u}, {0xbu, 0xbu}},
  /* 0x18 */ {{0x200u, 0x200u}, {0x800u, 0x800u}, {0x7u, 0x7u}},
  /* 0x19 */ {{0x200u, 0x200u}, {0x400u, 0x400u}, {0x8u, 0x8u}},
  /* 0x1a */ {{0x200u, 0x200u}, {0x800u, 0x800u}, {0x0u, 0x0u}},
  /* 0x1b */ {{0x200u, 0x200u}, {0x400u, 0x400u}, {0x0u, 0x0u}},
  /* 0x1c */ {{0x0u, 0x0u}, {0x80000000u, 0x80000000u}, {0xffffffffu, 0xffffffffu}},
  /* 0x1d */ {{0x40u, 0x40u}, {0x8u, 0x8u}, {0x2u, 0x2u}},
  /* 0x1e */ {{0x20u, 0x20u}, {0x20u, 0x20u}, {0x4u, 0x4u}},
  /* 0x1f */ {{0x1u, 0x1u}, {0x0u, 0x0u}, {0x0u, 0x0u}},
  /* 0x20 */ {{0x400u, 0x400u}, {0x2000u, 0x2000u}, {0x9u, 0x9u}},
  /* 0x21 */ {{0x400u, 0x400u}, {0x1000u, 0x1000u}, {0xau, 0xau}},
  /* 0x22 */ {{0x1u, 0x1u}, {0x0u, 0x0u}, {0x0u, 0x0u}},
};
} // namespace sga_abi
