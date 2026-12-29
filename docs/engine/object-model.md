# Object model

Game objects are IDs. Their data lives in components, each kept in its own memory pool. [C] confirmed in code, [L] likely.
158 components on three object types, 136 named. Names are cracked from hashes (lowercase, "c...component"); expect a few to be wrong.

## Object ID
| Bits | Meaning |
|---|---|
| 0-16 | Index [C]. 0x1FFFF means none |
| 17-21 | Object type [C] |
| 22-31 | Reuse counter, so old IDs stop matching [C] |

- Many objects store their own ID at +0x9C. [C]
- Type 2 is vehicles, 3 is people and animals (peds), 4 is objects. Component names say so; code also checks a type byte at object+0x30 for 2 and 3. [C]
- Vehicle column 1 is missing below: its lookup is 0x144DB7A10, but its pool was not matched.
- Lookup: row = index, column = component. The table gives a 16-bit slot, 0xFFFF for "has none". Address = pool start + slot * element size. [C]
- Type records start at 0x14ABBF3B0, 0x238 bytes each. Each holds a map from shared component number to that type's column. [C]
- Pool sizes come from config by name: 0x1450CEF40(config, count, nameHash, default). [C]

"Uses" counts direct calls and jumps to the lookup functions in the exe, not how often they run.

## Ped components
| Column | Component | Size | Lookup | Uses | Pool | Hash |
|---|---|---|---|---|---|---|
| 0 | ? | 0x100 | 0x14065fa70 | 21 | 0x1499ab258 | 6aaf4a8f |
| 1 | ? | 0x48 | 0x14410ffb0 | 1 | 0x1499ab070 | cddf61ec |
| 2 | cpedaibehaviourcomponent | 0x32a0 | 0x144f01400 | 230 | 0x1499ab058 | f3b227dc |
| 3 | cpedailodcomponent | 0x68 | 0x144e371c0 | 603 | 0x1499ab060 | e13a33a5 |
| 4 | ? | 0xe8 | 0x140faff90 | 14 | 0x1499ab148 | 60ed055e |
| 5 | cpedanimalcomponent | 0x1f8 | 0x144fab120 | 906 | 0x1499ab068 | 06585462 |
| 6 | cpedanimationcomponent | 0xa40 | 0x144f12500 | 681 | 0x1499ab078 | 78608ed4 |
| 7 | cpedappearancecomponent | 0x3d0 | 0x1450a16e0 | 175 | 0x1499ab080 | 191841ee |
| 8 | cpedattributecomponent | 0x6b8 | 0x14525f330 | 59 | 0x1499ab088 | 23f5b860 |
| 9 | cpedaudiocomponent | 0x100 | 0x144dd30d0 | 287 | 0x1499ab090 | caeb2935 |
| 10 | cpedavoidancecomponent | 0xe0 | 0x144f01260 | 66 | 0x1499ab098 | 561a0866 |
| 11 | cpedawarenesscomponent | 0x10b0 | 0x144f20050 | 590 | 0x1499ab0a0 | 3b8abd91 |
| 12 | cpedblackboardcomponent | 0x4350 | 0x144e6ea40 | 2079 | 0x1499ab0a8 | e83e1908 |
| 13 | cpedbreathecomponent | 0xd0 | 0x1450ea6d0 | 27 | 0x1499ab0b0 | addaf0c8 |
| 14 | cpedbuddycomponent | 0xcf0 | 0x145226dc0 | 514 | 0x1499ab0b8 | a5db42f1 |
| 15 | cpedcombatcomponent | 0x1d30 | 0x144edb7b0 | 346 | 0x1499ab220 | 0720fd0b |
| 16 | ? | 0x250 | 0x144fc0590 | 87 | 0x1499ab0c0 | 97e1910f |
| 17 | cpedconversationcomponent | 0x60 | 0x1407e55b0 | 41 | 0x1499ab0c8 | 71d37caf |
| 18 | cpedcorecomponent | 0x190 | 0x144e59150 | 945 | 0x149974c88 | 45d8a764 |
| 19 | cpedcovercomponent | 0x2250 | 0x1450bd950 | 474 | 0x14a21b6a8 | 0bdfbfe1 |
| 20 | cpedcreaturecomponent | 0x3e0 | 0x144fa1050 | 136 | 0x1499ab0d0 | 4d066124 |
| 21 | cpedcrowdcomponent | 0xe0 | 0x145238e40 | 38 | 0x1499ab0d8 | baa4e08e |
| 22 | cpeddistractioncomponent | 0xa0 | 0x140c91bb0 | 22 | 0x1499ab0e0 | 7645176c |
| 23 | cpeddrivingcomponent | 0x2fd0 | 0x1453d82c0 | 15 | 0x1499ab0e8 | 48ca9f13 |
| 24 | cpeddummycomponent | 0x38 | 0x14501d140 | 42 | 0x1499ab0f0 | d165c4d8 |
| 25 | cpedequipmentcomponent | 0x1d0 | 0x1450e1520 | 864 | 0x1499ab0f8 | fe911e89 |
| 26 | cpedeventcomponent | 0x69b0 | 0x144fdf400 | 956 | 0x149c3b738 | 931d9bba |
| 27 | cpedfacialcomponent | 0x590 | 0x1450bcca0 | 140 | 0x1499ab100 | c10fbf14 |
| 28 | cpedfacialanimcomponent | 0xeb8 | 0x1451dc370 | 19 | 0x1499ab108 | 87a07e0e |
| 29 | cpedfleecomponent | 0x8b0 | 0x145252a20 | 45 | 0x1499ab228 | f65f2a14 |
| 30 | cpedfootstepcomponent | 0x690 | 0x145007090 | 94 | 0x1499ab110 | 9a4225ac |
| 31 | cpedgadgetcomponent | 0x178 | 0x1418e6d10 | 28 | 0x1499ab118 | e03ddd81 |
| 32 | cpedgameplaycomponent | 0x3c0 | 0x144eda820 | 683 | 0x1499ab120 | ed67fe5f |
| 33 | cpedgesturecomponent | 0x4b0 | 0x144f664d0 | 143 | 0x1499ab128 | fc2b9c5e |
| 34 | cpedgraphicscomponent | 0x3d0 | 0x144e726b0 | 149 | 0x1499ab130 | b5157896 |
| 35 | cpedgroupcomponent | 0x28 | 0x144f02de0 | 441 | 0x1499fd280 | 5be76dc9 |
| 36 | cpedhorsecomponent | 0x170 | 0x144f03110 | 485 | 0x14a4aca80 | d51713c9 |
| 37 | cpedintelligencecomponent | 0x17a0 | 0x144fa1860 | 2103 | 0x1499ab140 | bc3caf19 |
| 38 | cpedinventorycomponent | 0xb0 | 0x1450ab0f0 | 94 | 0x1499ab150 | 4e53207a |
| 39 | cpediteminteractioncomponent | 0x4e0 | 0x14549d080 | 69 | 0x1499ab158 | d34184a6 |
| 40 | ? | 0xcf0 | 0x140aa1550 | 40 | 0x1499ab260 | 6b52d37d |
| 41 | cpedlookatcomponent | 0x19e0 | 0x144f99170 | 157 | 0x1499ab250 | 35a59956 |
| 42 | cpedmeleecomponent | 0x10dd0 | 0x144eda700 | 671 | 0x1499ab160 | c765e951 |
| 43 | cpedmemorycomponent | 0xb10 | 0x144f3aef0 | 940 | 0x1499ab168 | 7cfe3eb8 |
| 44 | cpedmotioncomponent | 0x6ef0 | 0x144d9f7c0 | 4685 | 0x1499ab170 | b8204649 |
| 45 | cpedmotivationcomponent | 0x1900 | 0x140512920 | 128 | 0x1499ab178 | b6d14f67 |
| 46 | cpednavigationcomponent | 0x16d0 | 0x144dd79f0 | 1828 | 0x1499ab180 | 97a9fe90 |
| 47 | cpedobjectivecomponent | 0x1730 | 0x140de5ee0 | 101 | 0x1499ab188 | bf26e590 |
| 48 | ? | 0x50 | 0x144e23c00 | 129 | 0x1499aad50 | 3924fd3a |
| 49 | ? | 0x20 | 0x140fd6200 | 14 | 0x1499aaff0 | 0f8359a8 |
| 50 | cpedphysicscomponent | 0xb80 | 0x144e63d10 | 2453 | 0x1499ab190 | bd9acb30 |
| 51 | cpedplayercomponent | 0x33c0 | 0x144da6540 | 2951 | 0x1499aaff8 | 147ba514 |
| 52 | cpedpopulationcomponent | 0x168 | 0x144e591d0 | 201 | 0x1499ab198 | 639f616b |
| 53 | cpedbackgroundnextcomponent | 0x290 | 0x14515c160 | 6 | 0x1499ab1a0 | 96e0b1ea |
| 54 | ? | 0x20 | 0x140dcade0 | 30 | 0x1499ab1a8 | 1a4fd767 |
| 55 | ? | 0x28 | 0x140a98b90 | 3 | 0x1499ab1b0 | df5e795a |
| 56 | ? | 0xa80 | 0x1450f21c0 | 801 | 0x1499ab1b8 | 3f0f5ebb |
| 57 | cpedhostagecomponent | 0x168 | 0x144fe0500 | 200 | 0x1499ab1c0 | 8b30e90e |
| 58 | cpedrobbercomponent | 0x350 | 0x144efb270 | 189 | 0x1499ab1d0 | 3bf4161e |
| 59 | cpedrolecomponent | 0x190 | 0x144ef6110 | 404 | 0x1499ab1d8 | aac20528 |
| 60 | cpedscenariocomponent | 0x2e0 | 0x144e23bb0 | 607 | 0x1499ab1e0 | 36ed32ef |
| 61 | cpedscenariopropcomponent | 0x48 | 0x144fbf8e0 | 126 | 0x1499ab000 | 4fe42942 |
| 62 | cpedschedulecomponent | 0xd0 | 0x1409ecbc0 | 19 | 0x1499ab1e8 | 00b30f73 |
| 63 | ? | 0xe8 | 0x1450af630 | 10 | 0x1499ab1f0 | 5f453638 |
| 64 | cpedscriptdatacomponent | 0x2b8 | 0x144ef6280 | 1528 | 0x1499ab1f8 | a0bebb44 |
| 65 | cpedspecialabilitycomponent | 0x80 | 0x14504fd60 | 33 | 0x149975a48 | 2c9ab9b5 |
| 66 | cpedspeechoverridecomponent | 0x28 | 0x142d5fd30 | 4 | 0x1499ab1c8 | d3f062fd |
| 67 | cpedsportscomponent | 0x2210 | 0x14520f7a0 | 374 | 0x1499ab200 | bc7ee44d |
| 68 | cpedstaminacomponent | 0xc8 | 0x1450dbe50 | 110 | 0x1499ab208 | fe3d112b |
| 69 | cpedtargetingcomponent | 0xbc0 | 0x145311f50 | 305 | 0x1499ab210 | f0885a65 |
| 70 | cpedtaskcomponent | 0xdb8 | 0x144da10f0 | 3490 | 0x1499ab218 | ce093d3d |
| 71 | cpedtransportusercomponent | 0xb30 | 0x144dd7540 | 2989 | 0x1499ab230 | 9c2ba349 |
| 72 | ? | 0x148 | 0x1455c2b30 | 34 | 0x1499ab238 | f20cf112 |
| 73 | cpedvfxcomponent | 0x2f0 | 0x14528ee90 | 53 | 0x1499ab240 | ee2874c2 |
| 74 | cpedwantedcomponent | 0xcce0 | 0x144f68b80 | 689 | 0x1499ab248 | 2affdc85 |
| 75 | cpedweaponcomponent | 0x1930 | 0x144f3a1d0 | 1281 | 0x1499ab268 | 7d94effb |
| 76 | cpedwitnesscomponent | 0x148 | 0x144ef6380 | 220 | 0x1499ab270 | 9ce999b3 |

## Vehicle components
| Column | Component | Size | Lookup | Uses | Pool | Hash |
|---|---|---|---|---|---|---|
| 0 | cvehiclephysicscomponent | 0x5e0 | 0x145314ea0 | 17 | 0x1499aad98 | 21b2178e |
| 2 | ctraincarriagecomponent | 0x1f0 | 0x144e2a320 | 274 | 0x1499aad88 | 3e9e67c8 |
| 3 | ctrainenginecomponent | 0x30 | 0x14006d460 | 12 | 0x1499aad90 | 6b66864f |
| 4 | ctrainsetcomponent | 0xe8 | 0x140830b10 | 23 | 0x1499fed00 | e289c7d8 |
| 5 | ctrainsignalcomponent | 0x50 | 0x141782080 | 14 | 0x1499ab050 | 805b9c98 |
| 6 | cvehicleailodcomponent | 0xa0 | 0x144da0df0 | 388 | 0x14a21b6a0 | 436b79ba |
| 7 | ? | 0x50 | 0x143b2a3d0 | 7 | 0x1499ab290 | 9ac7e10f |
| 8 | cvehicleanimationcomponent | 0x2c0 | 0x14066f0d0 | 75 | 0x1499aad80 | 69244913 |
| 9 | cvehicleaudiocomponent | 0x140 | 0x144ec34b0 | 60 | 0x1499ab298 | 10bd2238 |
| 10 | cvehicleavoidancecontrollercomponent | 0x3ec0 | 0x144dc4490 | 291 | 0x1499ab2a0 | f39e9fa9 |
| 11 | cvehiclecargocomponent | 0xa00 | 0x145406060 | 62 | 0x1499aade0 | 69c9b4cf |
| 12 | cvehiclecontrolcomponent | 0x160 | 0x144ec2d10 | 504 | 0x1499ab2a8 | a56cdd69 |
| 13 | cvehiclecorecomponent | 0x700 | 0x144db6340 | 198 | 0x149974db0 | fa73fb6b |
| 14 | cvehiclecoverprovidercomponent | 0x170 | 0x144eae8c0 | 22 | 0x1499ab2b0 | 794c877b |
| 15 | cvehicledoorcomponent | 0x560 | 0x144f1bf10 | 272 | 0x1499aada8 | 15afbc3c |
| 16 | cvehicledrivetraincomponent | 0x108 | 0x145056860 | 72 | 0x1499aadb0 | 8cfde3c3 |
| 17 | cvehicledrivingcomponent | 0x30e0 | 0x144e24670 | 1052 | 0x14a4b9c48 | b82edf62 |
| 18 | cvehicleenginecomponent | 0x218 | 0x1450572a0 | 397 | 0x1499aadb8 | 5253577d |
| 19 | cvehicleflightcontrollercomponent | 0x2d0 | 0x145299740 | 139 | 0x1499ab2b8 | da3e2cd2 |
| 20 | cvehicleflightmodelcomponent | 0x370 | 0x145148c90 | 77 | 0x1499aada0 | a449ac7d |
| 21 | cvehiclegadgetcomponent | 0x58 | 0x14518cf60 | 66 | 0x14a4b9970 | 2d389282 |
| 22 | cvehiclegraphicscomponent | 0xe0 | 0x144ec8c40 | 63 | 0x1499ab2c0 | 256fe741 |
| 23 | cvehiclehandlingdatacomponent | 0xc0 | 0x144fe37f0 | 382 | 0x1499ab2c8 | 38967e91 |
| 24 | cvehicleinstrumentcomponent | 0x18 | 0x140ad45f0 | 5 | 0x1499ab2d0 | cbdf36f4 |
| 25 | cvehicleinteriorcomponent | 0x18 | 0x1404338a0 | 2 | 0x1499ab2d8 | fc5f349f |
| 26 | ? | 0x90 | 0x14528a760 | 42 | 0x1499aadc0 | 5a47f635 |
| 27 | cvehicleleancomponent | 0x970 | 0x145048680 | 109 | 0x1499aad68 | c21b9b87 |
| 28 | cvehiclelightcomponent | 0xf0 | 0x144e9dbe0 | 161 | 0x1499ab2e0 | 6f1a6e50 |
| 29 | cvehiclememorycomponent | 0x2c0 | 0x144eb3550 | 209 | 0x1499ab2e8 | d5412988 |
| 30 | cvehiclemodcomponent | 0x530 | 0x144e68150 | 160 | 0x1499ab2f0 | 4d571335 |
| 31 | ? | 0x1a0 | 0x144fcff50 | 39 | 0x1499ab300 | cae30206 |
| 32 | ? | 0x140 | 0x144ff6d00 | 46 | 0x1499ab308 | d68f1bbb |
| 33 | cvehicleoarcomponent | 0x170 | 0x14528a7b0 | 76 | 0x1499aadc8 | 72257c88 |
| 34 | cvehicleoccupantcomponent | 0x538 | 0x14079e3b0 | 79 | 0x1499ab310 | e806f218 |
| 35 | ? | 0x120 | 0x144eb34d0 | 281 | 0x1499ab318 | 1b9c4147 |
| 36 | ? | 0x18 | 0x1457ca540 | 6 | 0x1499aad60 | d4706be7 |
| 37 | cvehicleplacementcomponent | 0x700 | 0x140a6dda0 | 14 | 0x1499ab320 | e1e75e66 |
| 38 | cvehiclepopulationcomponent | 0x1e8 | 0x144f855e0 | 311 | 0x1499ab328 | 02d45150 |
| 39 | cvehiclepropellercomponent | 0x2f8 | 0x144ebbf10 | 96 | 0x1499ab330 | a94e9c80 |
| 40 | cvehiclepropsetcomponent | 0x4b0 | 0x144f516d0 | 46 | 0x1499ab338 | 8b6f5ada |
| 41 | ? | 0x2e0 | 0x1406ca2d0 | 9 | 0x1499ab340 | e847e23e |
| 42 | cvehiclesubmersiblecomponent | 0x1a40 | 0x144dd0a10 | 74 | 0x1499aadd0 | 31008d58 |
| 43 | cvehiclesuspensioncomponent | 0x60 | 0x1424f1960 | 4 | 0x1499ab348 | 83e07ec6 |
| 44 | cvehicletaskcomponent | 0x5e0 | 0x144fe39f0 | 687 | 0x1499ab350 | b6ca0c94 |
| 45 | cvehicletowingcomponent | 0x128 | 0x144e4f2e0 | 151 | 0x1499aadd8 | 59eed46e |
| 46 | cvehiclevfxcomponent | 0x260 | 0x14502b780 | 73 | 0x1499ab358 | a12e0867 |
| 47 | cvehiclevfxtrailcomponent | 0x420 | 0x140ae2e40 | 3 | 0x1499ab360 | 220d3184 |
| 48 | ? | 0xa10 | 0x144f80af0 | 157 | 0x1499aad70 | 766780b6 |
| 49 | cvehicleweaponcomponent | 0x118 | 0x14518cf10 | 82 | 0x1499ab368 | 96315dfd |
| 50 | cvehiclewheelcomponent | 0x400 | 0x14515d910 | 477 | 0x1499aade8 | 0eb20303 |

## Object components
| Column | Component | Size | Lookup | Uses | Pool | Hash |
|---|---|---|---|---|---|---|
| 0 | cdoorinteractioncomponent | 0x90 | 0x14106b3a0 | 32 | 0x1499aadf8 | 2522ad15 |
| 1 | cobjectanimationcomponent | 0x2e0 | 0x1405e5f00 | 52 | 0x1499aaf30 | fead7089 |
| 2 | cobjectaudiocomponent | 0x30 | 0x140fdb9a0 | 39 | 0x1499aaf38 | 1ccb72b2 |
| 3 | cobjectcoverprovidercomponent | 0x130 | 0x1451041e0 | 14 | 0x1499aaf40 | 5a7fa136 |
| 4 | cobjectdamagecomponent | 0x20 | 0x14033dc90 | 19 | 0x1499aaf48 | 7b592544 |
| 5 | cobjectdoorcomponent | 0xc0 | 0x144fbbe70 | 526 | 0x1499aadf0 | baac5786 |
| 6 | cobjectdynamiccomponent | 0x20 | 0x1450449c0 | 48 | 0x14aad4590 | 8e728156 |
| 7 | cobjectelevatorcomponent | 0x50 | 0x1450ed730 | 69 | 0x1499aaf50 | a9dc0d4a |
| 8 | cobjectgraphicscomponent | 0x70 | 0x144e34260 | 46 | 0x1499aaf58 | 88ef480b |
| 9 | cobjectpedcomponent | 0x380 | 0x14523b630 | 43 | 0x1499aaf60 | c315361c |
| 10 | cobjectphysicscomponent | 0x310 | 0x144dd11e0 | 320 | 0x1499aae10 | be05802b |
| 11 | cobjectpickupcomponent | 0x1b0 | 0x144fa4a90 | 250 | 0x14aad4560 | fc0986a5 |
| 12 | cobjectpopulationcomponent | 0x20 | 0x1451a30d0 | 7 | 0x1499aaf68 | 90cb8203 |
| 13 | cobjectprojectilecomponent | 0x310 | 0x14536abf0 | 161 | 0x1499aaf70 | f377874e |
| 14 | ? | 0x48 | 0x14504f550 | 9 | 0x1499aaf78 | e5d717f4 |
| 15 | cobjectpropsetcomponent | 0xc0 | 0x1450d94f0 | 52 | 0x1499aae00 | ccde729d |
| 16 | ? | 0x68 | 0x144ff6940 | 1 | 0x1499aafa0 | c6582a31 |
| 17 | cobjectrobberycomponent | 0x20 | 0x1401b01d0 | 91 | 0x1499aaf80 | 8bae8f63 |
| 18 | cobjectrocketcomponent | 0x80 | 0x141d58ac0 | 10 | 0x1499aaf88 | 0e55b0e8 |
| 19 | cobjectropecomponent | 0x38 | 0x1453c0100 | 156 | 0x1499aae08 | 75b1aefb |
| 20 | cobjectscenarioownershipcomponent | 0x18 | 0x1415c2250 | 2 | 0x1499aaf90 | ed76baf2 |
| 21 | cobjectspeedsigncomponent | 0x28 | 0x142b06540 | 3 | 0x1499aaf98 | 1430774a |
| 22 | cobjectsprinklercomponent | 0xc0 | 0x140994690 | 4 | 0x1499aafa8 | c9c59fc2 |
| 23 | cobjectswayablecomponent | 0x860 | 0x140a33210 | 8 | 0x1499aafb0 | 9db9109d |
| 24 | cobjecttaskcomponent | 0x160 | 0x1452feab0 | 69 | 0x1499aafb8 | efe93058 |
| 25 | cobjecttrafficlightcomponent | 0x20 | 0x145043510 | 12 | 0x1499aafc0 | e81869c8 |
| 26 | cobjecttrajectorycomponent | 0x10b0 | 0x144eea0c0 | 55 | 0x1499aafc8 | 0e4d144a |
| 27 | cobjectvehiclemodcomponent | 0x530 | 0x144fc9b60 | 14 | 0x1499ab2f8 | c8476d31 |
| 28 | cobjectvfxcomponent | 0xd0 | 0x144e8f970 | 10 | 0x1499aafd0 | 0ef3d9ee |
| 29 | cobjectweaponcomponent | 0x2060 | 0x144eaa5c0 | 154 | 0x1499aafd8 | 585b2c0f |
| 30 | cprojectilephysicscomponent | 0x290 | 0x14536aba0 | 39 | 0x1499ab018 | 51a1ea49 |

## Lookups that work on any object type
| Shared number | Function | Uses |
|---|---|---|
| 0 | 0x145162130 | 148 |
| 0 | 0x143087370 | 1 |
| 1 | 0x144e25990 | 319 |
| 2 | 0x144dc8c00 | 10 |
| 2 | 0x143b35d30 | 5 |
| 3 | 0x144ef4370 | 37 |
| 3 | 0x1409c93d0 | 13 |
| 4 | 0x140380350 | 10 |
| 4 | 0x1419cb2a0 | 6 |
| 5 | 0x140f5f150 | 23 |
| 6 | 0x1450bb780 | 1821 |
| 6 | 0x140651ef6 | 1 |
| 6 | 0x140dd1666 | 1 |
| 6 | 0x1407cbaf0 | 0 |
| 6 | 0x1413b9225 | 0 |
| 7 | 0x140adfbd0 | 19 |
| 7 | 0x141869b30 | 2 |
| 8 | 0x144e29d60 | 36 |
| 9 | 0x14527b390 | 10 |
| 9 | 0x144eeb640 | 8 |
| 9 | 0x1413f3596 | 1 |
| 10 | 0x14179bba0 | 12 |
| 10 | 0x142751110 | 6 |
| 11 | 0x1454bc500 | 45 |
| 11 | 0x140d23460 | 42 |
| 11 | 0x145bb5cc0 | 1 |
| 12 | 0x1454c0f00 | 41 |
| 12 | 0x14113c280 | 14 |
| 13 | 0x144fc04a0 | 77 |
| 13 | 0x140c7ff90 | 55 |
| 14 | 0x140c19100 | 9 |
| 15 | 0x144eb0080 | 59 |
| 15 | 0x1400f85a0 | 12 |
| 16 | 0x140a31fe0 | 11 |
| 16 | 0x143c27df0 | 5 |
| 17 | 0x145ecc0b0 | 9 |
| 17 | 0x142dd7440 | 4 |
| 19 | 0x144fa0d70 | 59 |
| 19 | 0x1412b3d10 | 48 |
| 20 | 0x1451ba520 | 5 |
| 20 | 0x140dc0340 | 2 |
| 20 | 0x140a2c8d6 | 1 |
| 20 | 0x1410d9b86 | 1 |
| 20 | 0x1415237c6 | 0 |
| 21 | 0x1455b0540 | 3 |
| 21 | 0x1425e64f0 | 1 |
| 22 | 0x144dc3fe0 | 106 |
| 23 | 0x144eb3780 | 1384 |
| 23 | 0x1400f7490 | 150 |
| 24 | 0x144e681d0 | 48 |
| 24 | 0x14032f9d6 | 1 |
| 24 | 0x14261a530 | 1 |
| 24 | 0x141b4e226 | 0 |
| 25 | 0x142524430 | 3 |
| 25 | 0x144edaf70 | 3 |
| 26 | 0x144edc640 | 114 |
| 27 | 0x144dd1230 | 689 |
