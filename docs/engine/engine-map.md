# Engine map

Draft 4, 2026-12-23. Sources: the exe in Binary Ninja, and recorded runs. [C] confirmed, [L] likely.
The build has no class names left. Names here are cracked from hashes (joaat, lowercase), so capitals are lost: ccovermanager = CCoverManager.
Expect about 5 of the 178 system names to be coincidences. A function's behaviour should confirm a name before you rely on it.

## 1. Boot
- Entry 0x1456A1EC8, C runtime start 0x1456A1D54. [C]
- 0x14221EDC0 sets up platform and base services. [L]
- Graphics startup 0x142478440, reached from 0x1419F4DF0. [C]

## 1b. Main loop
0x1453EBFE0 is the app's phase switch. Phase 1 calls 0x14081B200, phase 2 calls 0x14081B270 (start all systems), phase 3 calls 0x140812620 once per frame. Setting the next phase: 0x140813660. [C]

One frame, 0x140812620, in order:
1. 0x142361910, 0x142246930: start of frame.
2. 0x1423C1540: store the frame start time (ring of 5). [C]
3. 0x1421B6CA0: **the game update**. [C]
   - 0x141D83960 steps the game state machine.
   - 0x1454267A0(registry, 1) runs update list 1.
   - 0x1428BC4A0, then 0x1454267A0(registry, 2) runs update list 2.
   - 0x1407B5A80, 0x1406C5350, 0x142622120, 0x140B3E560: work after the lists.
4. 0x1423CB230, then 0x1423CF6A0(1): wait for the render thread and hand the frame over. [L]
5. 0x1423C1660: store how long that wait took. [C]
6. 0x1422264D0, 0x142434490, 0x1421C2E60, then exit checks. 0x142434490 runs only when 0x1497DFE50 is 1.
7. 0x1423C15D0, 0x142246970, 0x1409EF0E0: end of frame.

Game state machine: state at 0x1498F828C, set by 0x141AC7760. It repeats within one frame until the state stops changing. [C]

| State | Function | What it does |
|---|---|---|
| 0, 10 | none | Running normally |
| 1 | 0x14582A8D0 | Goes to 3 |
| 2 | 0x1421B7060 | Goes to 1 |
| 3 | 0x1421B7070 | Waits on startup loads (up to 60 s for the last one), then 4 |
| 4, 5, 6 | 0x1421B71A0, 0x1421B71E0, 0x1421B7200 | Startup steps |
| 7, 8 | 0x1421B7240 | Load the world (modes 4, 8), start the session (16, 32), then 0 |
| 9 | 0x1421B7300 | Goes to 10 |
| 11, 12 | 0x1421B7310, 0x1421B7430 | Wait on a condition, then 0 (11 can go to 12) |
| 13 | 0x1421B7530 | Load the world only, then 0 or 16 |
| 14 | 0x1421B7620 | Tear down, load the world, start the session, then 0 |
| 16 | 0x1421B7670 | Goes to 0 |

## 2. System registry
Every game system is registered by hash in one place, 0x14589F0E0. [C]

| Function | Role |
|---|---|
| 0x141BB1CF0(function, hash, flag) | Register an init function |
| 0x141BB1BD0(entry, hash, mode) | Make one init wait for another |
| 0x141BB1C30(function, hash) | Second function per system, most likely shutdown [L] |
| 0x141BB1B00(function, hash) | Register an update function |
| 0x141BB1B60(hash) / 0x14589F3D0 | Open / close an update group |

- Run by 0x142225870(registry, mode). Each system's function is called with the mode number. [C]

| Mode | When it runs | Runner |
|---|---|---|
| 2 | App start | 0x1421B8960 |
| 4, then 8 | Loading the world; state goes to 1 | 0x1421B7680 |
| 16, then 32 | Starting a session; state goes to 2 | 0x1421B77C0 |

- State number 0x1471275B8. The first script update runs at the end of the session start (0x140B1AE10, cTheScripts). [C]
- "World" and "session" are my words for what these runners do. [L]
- The registration code also has four stages per mode, which order the work. The second list has its own modes 1, 4, 8. [C]
- 936 entries, 512 systems, 178 named (35%).

## 3. Update order
First list (0x14589F120):
1. 667fb370 0x14093dc10
2. cplatform 0x1409dd790
3. 45b950ac 0x141c398a0
4. 52d59c5d 0x1421c6c80
5. 59da177b 0x1402b5760
6. cnetwork (group)
7. 2d5bc9fc 0x140333c90
8. network 0x1401da1f0
9. cpersistencemgr 0x140bbc240
10. cff8e8f8 0x140004380
11. cscreenshot 0x14223cd30

Second list (0x14589F200):
1. misc (group)
2. 54283b57 0x140004380
3. 95b099cd 0x1406c3940
4. 4a825a8b 0x14067b730
5. 1b02d5bb 0x1405399f0
6. cscene 0x1421c1d50
7. 34e25b24 0x1435bb6a0
8. 568ca1fa 0x145534c80
9. 00401185 0x142b417b0
10. b898edd3 (group)
11. cfa184d1 0x1404ab570
12. 73f6b337 0x140ca3370
13. cthescripts 0x140b1ae10
14. 446b10e6 0x1405df580
15. c685baf5 0x140a05770
16. cc3ba53a 0x14048ebe0
17. 24f2c141 0x140b18e00
18. 3d068a64 0x140470a10
19. 11a85335 0x14048ebe0
20. 2028175c 0x141158300
21. 4819bf6e 0x140a2d5b0
22. 50dd0ef5 (group)
23. audio 0x142431600
24. cd438623 (group)
25. 2dcd15d9 0x143b2cd50
26. a7b04034 0x140004380

## 4. Threads
All made by 0x141AD0FD0(function, argument, stack, priority, nameHash). The hash also looks up priority and core settings in a loaded table (0x141B67CD0). [C]

| Hash | Name | Thread function | Notes |
|---|---|---|---|
| 08ee0c0f | render | 1423cefb0 | [C] name is a single word |
| ee295129 | | 142481e90 | GPU submission [C] |
| 94ec3de8 | mediadecoderthread | 1433a45c0 | uses Media Foundation [C] |
| cbdef60f | resourceplacementthread | 142592c50 | [L] |
| 25ab0b59 | nettaskworker | 1441eb4f0 | [L] |
| e293d4e0 | ainavdispatchthread | 145b6bf10 | [L] |
| by core | | 1425785c0 | aiNavThread workers, name string in exe [C] |
| 6ca5d587 | | 1441f18b0 | waits on sockets [C] |
| 0aaf0c57 | | 141e95040 | time critical, likely audio mixing [L] |
| 9c05fa82 | | 1443adc40 | time critical, likely audio mixing [L] |
| f235b049 | | 141da8740 | time critical, same audio object [L] |
| none | | 142215a60 | time critical timer |
| none | | 1428c70a0 | beside the DirectStorage code, likely streaming [L] |
| none | | 14221c1f0 | job workers, one per slot [L] |
| ec9fe6d3, e2a9721d, 4dae2c6c, e191d9f7, cdcf5f59, c2236321 | | 142a8b060, 142a8b700, 1425a56f0, 143da3d60, 1443b1350, 1441ec190 | not identified |

## 5. Systems
### Named
| Hash | Name | Init | Shutdown | Update |
|---|---|---|---|---|
| bd14ef85 | assetdata |  | 1437e7160 |  |
| b80c6ae8 | audio |  |  | 142431600 |
| 6c7320d3 | backgroundscripts | 145b4c060 | 142f5a760 |  |
| 699f82a8 | caibehaviourmanager |  | 142cfe780 |  |
| f892dcc3 | caimemorymanager |  | 1435fecb0 |  |
| 981b7219 | caimhelper | 145b3cf30 | 143c7d7c0 |  |
| 30259401 | cainodestore | 145c4a8b0 |  |  |
| 7df9e5f9 | cambientanimationmanager | 145955790 | 140004380 |  |
| a571eef5 | cammanager | 141e199e0 | 143238140 |  |
| a3e2bf14 | canimalattractormanager | 145b546e0 | 142780580 |  |
| f88bdac8 | canimmanager | 14594f0c0 | 1431888c0 |  |
| d2cfbc62 | canimscenemanager |  | 143155700 |  |
| 9148e96d | cbehaviormanager | 141d9a8f0 | 1431a2840 |  |
| 40e7294b | cblipcomponent | 145c1ed60 |  |  |
| a86d871c | ccarrydatamgr |  | 143048230 |  |
| 7e5bc866 | ccheat | 1430134a0 |  |  |
| 54f8bb2c | cclock | 1430136e0 |  |  |
| 7e653152 | ccombatdirector |  | 142e84c60 |  |
| 7d65b3e8 | ccombatinfomgr | 145bec0e0 | 142786460 |  |
| 140aada5 | cconditionalanimmanager |  | 142d02d70 |  |
| 47feac03 | cconditionalmodifierdatamanager | 145893e70 | 14373eff0 |  |
| 29c467b4 | ccontenttagmanager | 143b26230 | 143b265c0 |  |
| bad9cab5 | ccontentvalidationmanager | 143b27840 | 143b27a00 |  |
| d6761487 | ccontrolmgr | 141e09dc0 |  |  |
| 2714201f | cconversationmanager | 142d0bfa0 | 142d0c990 |  |
| 02b33261 | ccovermanager |  | 143bb89a0 |  |
| 969a63e3 | ccrowdmanager |  | 142d14f40 |  |
| 12a3931b | cdamagedatamanager | 145c0d350 | 143bb6790 |  |
| 53e3fdcc | cdeeplinkprocessor | 14292fbc0 | 142930170 |  |
| ef740ff9 | cdispatchdatamanager | 145ba84a0 | 142f21770 |  |
| 4f163461 | centityinteractiondatamgr |  | 142fee790 |  |
| ec8d60b5 | centityinteractionhelper |  | 142fefe00 |  |
| f3bcaf9d | ceventdatamanager | 1457219a0 | 142717a50 |  |
| cf769544 | ceventgroups |  | 1426af660 |  |
| 336e8884 | cexithelper | 1431ac6a0 | 1431acd50 |  |
| 1715fd90 | cexplosionmanager | 145eb4d40 | 14253da30 |  |
| c2471be7 | cextracontentwrapper | 145b1c340 |  |  |
| 92381b48 | cfishingdatamgr |  | 142c88500 |  |
| c7155016 | cfocusentitymgr | 145885500 |  |  |
| cd86c3fe | cgamelogic | 145b8f890 | 1429406e0 |  |
| 7c23df44 | cgameplaymarkermanager | 145ba4840 | 142d0e3d0 |  |
| 72377418 | cgamesituation | 145b5fc60 | 1430267d0 |  |
| 0e4c9fbc | cgameworld | 142670f60 |  |  |
| 923c98a5 | cgaragemanager | 145a2ce60 | 142943e60 |  |
| 10951fd5 | cgesturemanager | 145d3bec0 | 1431ad880 |  |
| b35d76bb | cgroupvariationmanager | 145bcf7e0 | 143b67430 |  |
| 28a11fdd | challengemanager | 1459ed3a0 | 142f62d10 |  |
| 0744e0c2 | chandlingdatamgr | 1458133f0 | 14380f150 |  |
| e0d4eb99 | cinteriorproxy | 141744770 |  |  |
| 63812098 | cinventoryaudio | 145963380 | 14243f520 |  |
| 2c82d4b7 | cinventorymanager | 142eddc70 | 142edde80 |  |
| 8de55e30 | claddermanager | 145955790 | 142bf6dc0 |  |
| 05bb25da | claddermetadatamanager | 145946cd0 | 145946cf0 |  |
| 66ef616b | clivemanager |  | 14220f3b0 |  |
| 2c96511e | clootabilitymanager |  | 145ac81a0 |  |
| 005812b4 | clootdatamgr |  | 14302df00 |  |
| e7f472a3 | cmeleemanager |  | 1437cb590 |  |
| b27b108c | cmodelinfomanager |  | 14376cfb0 |  |
| b6331929 | cnetwork | 141dcc620 | 142209ef0 | (group) |
| e20944c5 | cnetworktelemetrymgr | 145a58e10 | 14263cc20 |  |
| bb681192 | cobjectivemanager |  | 142d43750 |  |
| 495e2a6b | cobjectpopulation | 145b97c80 | 142bf9330 |  |
| efe93058 | cobjecttaskcomponent | 145ef7fe0 |  |  |
| 91ed20d7 | cocclusion | 145b1b510 | 143258c30 |  |
| 0756aa5d | cocclusionquerymanager | 145b81550 | 142d3e180 |  |
| dd57735d | contentpools | 145c07960 | 140004380 |  |
| 0193dedc | contenttimecyclemanager |  | 143346c40 |  |
| 74599d94 | cpedmodelinfo | 145ab6b30 | 14376f380 |  |
| c09bae66 | cpedpopulation | 143b68be0 | 143b68df0 |  |
| f0cb2020 | cpedschedulemanager | 145bad5d0 | 1424d8fd0 |  |
| e5f7d7d6 | cpedutilitymanager |  | 1424cc090 |  |
| 09a59ff3 | cpersistencemgr |  | 142654ec0 | 140bbc240 |
| c0716e49 | cpersistentcharacterinfomanager | 145bcf830 | 142859240 |  |
| a8756b37 | cpersistentcharactermanager | 145bd7490 | 142859040 |  |
| 57a6dac6 | cphotomodemanager |  | 142361770 |  |
| 782937ba | cphysics | 14390d390 | 14390d420 |  |
| 6ec4812b | cpickupdatamanager |  | 143345030 |  |
| a69ecc96 | cpickupmanager | 145be5d10 | 14333fa80 |  |
| b5da66b1 | cplatform | 1458e22b0 | 14292cab0 | 1409dd790 |
| 26403150 | cplayeractionmgr | 145a67fc0 | 1436d3af0 |  |
| 82d2b768 | cplayerprofile |  | 1427f0ec0 |  |
| d02171e7 | cplayerswitch | 145a78280 | 1421b9290 |  |
| 477402be | cpoimarkermanager | 142b1ed90 | 142b1edf0 |  |
| 7840472b | cportal | 142667c00 | 142667e70 |  |
| 09413bb7 | cportaltracker |  | 142669ad0 |  |
| a0171876 | cpropcontainercomponent | 145c1b720 | 143bfb940 |  |
| b3d2927e | cpropsethandler | 145bb09d0 | 142c06480 |  |
| da84b2ea | crandomeventmanager | 145872cb0 | 143a57de0 |  |
| 9eaf5465 | crenderer | 140cba630 | 142605980 |  |
| a7a2930c | crendertargetmgr |  | 142610fc0 |  |
| e905ee7e | crenderthreadinterface |  | 140004380 |  |
| 1204952b | crestart | 145955790 | 140004380 |  |
| f72cc701 | croadblock | 145b3c750 | 142f584c0 |  |
| 5a875d9d | croadnetwork | 145794b90 | 1435e60f0 |  |
| 855bdf6c | cscenarioactionmanager |  | 1433b8370 |  |
| 7731e590 | cscenariomanager | 14587e420 | 1433e07d0 |  |
| c5d4866b | cscene |  | 1421c1910 | 1421c1d50 |
| 70b5bb62 | cscreenshot |  |  | 14223cd30 |
| a258fab4 | cscriptcars | 14587ce20 |  |  |
| 481538de | cscriptdebug | 140004380 | 140004380 |  |
| 5417f27f | cscriptentities | 145955790 |  |  |
| e2156445 | cscripthud | 1429e4600 | 1429df820 |  |
| 806a092f | cscriptpeds | 145b14670 | 1429e2c80 |  |
| ff7be48f | csettingsmanager |  | 142247740 |  |
| 99a20455 | cshaderlib | 1409617e0 |  |  |
| 642d1287 | csharedawareness | 145b56fd0 | 1435315c0 |  |
| 3037a285 | csportsdatamgr |  | 142c8ae80 |  |
| 567a3dfd | cstaticboundsstore |  | 1423db0e0 |  |
| fe7a308b | cstatsmgr | 1459994f0 | 143328e20 |  |
| 1e4604f5 | cstoredvehicles |  | 1424ef4b0 |  |
| 9a0892b1 | cstreaming | 141d65f10 | 14227b700 |  |
| dffc5283 | ctask | 145ab4490 | 1433b6210 |  |
| 249760f7 | cthescripts | 1429deb90 |  | 140b1ae10 |
| 36860703 | ctrain | 143832870 | 1438328d0 |  |
| a8b63f65 | ctuningmanager |  | 1433b6fa0 |  |
| 8a22e948 | ctyredatamanager | 145955790 |  |  |
| 5d4ecbd7 | cuawavauatvwsptfxobjects | 145b24c90 | 142b1dda0 |  |
| 426cc533 | cunlockmanager | 145b1d950 | 142b25c50 |  |
| d7d3302b | cupttrainssystem | 143b6f5d0 | 140004380 |  |
| 53ba7867 | cuserdisplay | 141e03cf0 |  |  |
| f820aaa9 | cvehicle | 145955790 |  |  |
| c2f04b3a | cvehiclemetadatamgr |  | 142e61b90 |  |
| cc6d84e1 | cvehiclemodelinfo | 141c290f0 | 143770770 |  |
| b5ca7158 | cvehiclepointsmgr | 145c4ce50 | 142e61bb0 |  |
| ab533b92 | cvehiclepopulation | 145bb0e70 | 143106230 |  |
| bc186f00 | cvisualeffects | 1457780e0 | 143358080 |  |
| ab925927 | cvolumemanager | 145b4d5d0 | 14266da50 |  |
| 7c352747 | cwarpmanager |  | 1421c3eb0 |  |
| b1c90505 | cweaponmanager | 145b581e0 | 142551500 |  |
| a37fd148 | cwitnessinformationmanager |  | 142377ba0 |  |
| 8aec7a02 | decoration |  | 1425d9fd0 |  |
| 73bffeb1 | dlcshutdown |  | 14227b810 |  |
| c33dc8b6 | elevatormanager | 145becc90 | 142c0ebe0 |  |
| f0ceb3d9 | entitytrackermanager | 145b51070 | 140004380 |  |
| 8f2c6c4e | facialenginemanager | 141fcb3f0 | 142bc4810 |  |
| ca5ed810 | fwanimdirector | 142bb5d50 | 142bb6980 |  |
| 7a9bbf11 | fwclipdictionarymanager |  | 142bc1720 |  |
| 24730dbb | fwdwdstore |  | 1423d5cb0 |  |
| 6b086952 | fwfragmentstorewrapper |  | 1423d6180 |  |
| 27508eea | fwlanguagepack |  | 14375d800 |  |
| 280679d4 | fwmetadatastore |  | 142226fc0 |  |
| 94ef3e52 | fwmotiondictionarymanager |  | 142bc8660 |  |
| 8c563818 | fwmotiondictionarystore |  | 1423d8be0 |  |
| 0f9279a5 | fwmotionsetmanager | 145b294c0 | 142bc8b90 |  |
| 43198286 | fwtimer | 145a55240 |  |  |
| f9c93f03 | fwtxdstore |  | 1423dbc50 |  |
| a64a7aa5 | instancestore | 141d88780 |  |  |
| ec6c8872 | interactionpersistencemanager |  | 1426552d0 |  |
| 251d35bf | lightemittersystem | 145b5fba0 | 1435caf80 |  |
| 5d795831 | lightentitymgr | 1435cc080 | 1435cc260 |  |
| 6d709337 | lightpopulation | 141d40b40 | 1435c9e20 |  |
| a478703e | lights | 14573fdb0 |  |  |
| 5c230601 | locoavoidance | 1431c9880 | 1431c98b0 |  |
| d1c6a9af | locosystem | 1457e2330 | 1432020f0 |  |
| cb027e36 | lodlights |  | 1435cd0c0 |  |
| e7c56e9c | misc |  |  | (group) |
| 77e1617a | missionmanager | 1459884f0 | 142b1c560 |  |
| b1bd3841 | network |  |  | 1401da1f0 |
| 34d90761 | ped | 145b52640 | 142db3720 |  |
| 0f297ed8 | pedgoresystem | 145c5feb0 | 1433a8d50 |  |
| 2c03ffb8 | pedlookatdatamanager |  | 142d74dc0 |  |
| 1de3e03f | pedmotiondatamanager |  | 14598ab30 |  |
| d7da0cc0 | population |  | 142362770 |  |
| 4583ac6a | population::init | 1423626c0 |  |  |
| 6e413d11 | postfx | 141e777e0 |  |  |
| 7cebce99 | powergrid | 145721f60 |  |  |
| 8cad0189 | promptmgr | 145a742a0 | 1422d7260 |  |
| 1e8d253a | respawndata | 141dc6040 | 145accdc0 |  |
| 11bde90f | robberymanager | 145bdc3e0 | 142e00530 |  |
| 7403f5b1 | scriptcontentmanager |  | 1429e5720 |  |
| 3d861e83 | securitylights |  | 1435d5310 |  |
| dbbe8dac | terrain | 143285ee0 | 143286c70 |  |
| 99653083 | tiledtexture | 141da5270 |  |  |
| 21ba2d30 | trackinst | 1457953e0 |  |  |
| 52ae9cff | videoplayback |  | 1433a66f0 |  |
| b770cd4f | wantedmanager |  | 142366140 |  |
| cadd9676 | water | 1426205c0 | 142621d90 |  |
| bab1b2fb | worldevents | 142b29be0 | 142b29e90 |  |

### Names confirmed by the files each system loads
| System | File |
|---|---|
| water | common:/data/watertune.xml |
| cstreaming | platformcrc:/data/streaming |
| lightemittersystem | platform:/data/lighting/meshlightemitters |
| lights | platform:/data/lighting/GoboIntensityMultipliers |
| lightpopulation | platform:/data/lighting/cameraLight |
| cdeeplinkprocessor | platform:/data/deeplinks/DeepLinkTypeParserData |
| cvisualeffects | platform:/data/effects/ptxCurlNoiseVectors |
| crenderer, postfx | platform:/shaders/v2 |

Unnamed systems with a clue: 1ee0812b loads particle data and shaders; e782a671 loads cover tuning; 124794d9 reaches the facial clip sets; fc9e83f2 reaches the animal physics data.

### Not named yet
| Hash | Name | Init | Shutdown | Update |
|---|---|---|---|---|
| a4fc8d85 |  |  | 142b307f0 |  |
| 772afff5 |  |  | 142828ef0 |  |
| 6b206ab7 |  |  | 140004380 |  |
| 3a6e0f36 |  |  | 142b6e390 |  |
| ea5301b5 |  |  | 140004380 |  |
| 453fe2b2 |  |  | 142b8fa00 |  |
| 5ac0bbd0 |  |  | 142bc5cf0 |  |
| 109b2eac |  |  | 142b8f8f0 |  |
| 4c00064e |  |  | 142b6e1d0 |  |
| ca51864f |  |  | 142c8c9e0 |  |
| e12a1646 |  |  | 142caa350 |  |
| e7a5b6d4 |  |  | 142d09780 |  |
| 268cc7cc |  | 145a67f80 | 142d709f0 |  |
| 4a8930e3 |  |  | 142da1ec0 |  |
| bad8dd7f |  |  | 142e1bdf0 |  |
| 98baeb05 |  |  | 142a146a0 |  |
| 93bb2bb2 |  | 145d15da0 | 142e7a5e0 |  |
| 109e83ec |  | 145897190 | 142b07bb0 |  |
| 4220ae24 |  |  | 14275aaa0 |  |
| 9a824aaf |  |  | 1427aa4c0 |  |
| 9fe83faa |  |  | 142653b90 |  |
| 09a2b81e |  |  | 142fe8be0 |  |
| b4b3362c |  |  | 145c45c50 |  |
| 5563d6fa |  | 14302a570 | 14302a7f0 |  |
| 7e73925f |  |  | 14302b1d0 |  |
| 1bf3bc29 |  |  | 1430658f0 |  |
| 0c6ef44b |  |  | 1430bcd30 |  |
| 3d771dfd |  |  | 142fe8b90 |  |
| d477f5a7 |  |  | 1430de2b0 |  |
| 43cc2874 |  |  | 1430d5dc0 |  |
| 72853da9 |  |  | 140004380 |  |
| 05eee381 |  |  | 1425f53e0 |  |
| f4ff4af7 |  |  | 1430d5b40 |  |
| 3aa5deb6 |  | 145a42ec0 | 1431a2d30 |  |
| 52c0b6f8 |  | 14583c5f0 | 142bc8200 |  |
| 651b4168 |  |  | 142bc78b0 |  |
| cdca106a |  |  | 140abe3e0 |  |
| c4a175c6 |  |  | 140abe520 |  |
| 6a2cda6b |  |  | 140abe480 |  |
| 77b004c6 |  | 141dfffa0 | 142bcc250 |  |
| edcf3461 |  |  | 142bc3b30 |  |
| a625408a |  | 145955790 | 140004380 |  |
| c68f26a0 |  | 145bd3b30 | 142bce400 |  |
| e3634ca1 |  | 1458d62f0 | 142bcc490 |  |
| f80b324d |  |  | 1431ae3b0 |  |
| ebc4e679 |  | 145c047d0 | 1429589e0 |  |
| 1495d1e2 |  | 1458d7360 | 142bc6e50 |  |
| 0cbe2dab |  | 145b7a260 | 1430d0f60 |  |
| 81cf64b8 |  |  | 143154eb0 |  |
| 8f569024 |  |  | 1428b7c10 |  |
| 21b66612 |  |  | 141d5d040 |  |
| 3ce0b968 |  | 145a44530 | 14324e310 |  |
| fbe9940f |  | 141dbeea0 | 1428be700 |  |
| 27dc9e14 |  |  | 1432e8340 |  |
| c0b126c2 |  |  | 1432ed430 |  |
| f4aaf607 |  | 141d3fe80 | 14262dd60 |  |
| 37bfe263 |  |  | 140004380 |  |
| ee47744c |  |  | 14333a1f0 |  |
| 3d8619ee |  | 145aa2570 | 142ebf5e0 |  |
| 4cd5b068 |  | 145af61e0 | 142f65a90 |  |
| 1a0475fb |  |  | 1429df490 |  |
| 0b3a5867 |  |  | 1429dfaf0 |  |
| f94a04df |  | 145955790 | 140004380 |  |
| f43fc31b |  | 145b1f130 | 142f71370 |  |
| 5cc1a8ae |  |  | 142f5add0 |  |
| cff8e8f8 |  |  | 1433a77e0 | 140004380 |
| 424e6b1a |  | 14591fd90 | 1433ac6c0 |  |
| 0b516267 |  |  | 1421b92a0 |  |
| e7de7e92 |  |  | 14294ef40 |  |
| 1f713cf3 |  |  | 142d027c0 |  |
| 490bf146 |  |  | 1425f28c0 |  |
| 22652a82 |  |  | 14263ceb0 |  |
| afc05059 |  |  | 1430d70b0 |  |
| 530dc09f |  |  | 1433f6be0 |  |
| 0241e052 |  |  | 1433f6c80 |  |
| fb13ad44 |  |  | 1433f6a30 |  |
| afd05fd0 |  |  | 1433f6900 |  |
| 584bba30 |  |  | 1433f6b40 |  |
| fedb08ad |  |  | 140004380 |  |
| 4b15eb2a |  |  | 1434296b0 |  |
| 9ca87ae0 |  |  | 140004380 |  |
| 6eab0624 |  |  | 143411820 |  |
| f620c6b6 |  |  | 143411870 |  |
| a203ea4b |  |  | 142d6d7c0 |  |
| f3f06674 |  |  | 140004380 |  |
| 378b506c |  |  | 140004380 |  |
| 52cea24c |  |  | 140004380 |  |
| 9086ac62 |  |  | 140004380 |  |
| f3ce5526 |  |  | 14293f380 |  |
| c991f0ed |  | 145b8ac40 | 1429d5f80 |  |
| b339e0cb |  |  | 14300d9f0 |  |
| 03656c3d |  |  | 142a20f00 |  |
| 4ba17616 |  | 145b1e9f0 | 142f68c30 |  |
| a2ed1e5f |  |  | 142b12ed0 |  |
| 59d9147b |  |  | 142f6f9e0 |  |
| 667fb370 |  | 141db2820 | 142afe460 | 14093dc10 |
| fc9e83f2 |  | 1424269b0 | 14242ef70 |  |
| bd07398c |  | 14573f0e0 | 143539a00 |  |
| e9b96fae |  | 142283c30 | 142298860 |  |
| 0f0ad5fc |  | 145b52ad0 | 14294f620 |  |
| 77366627 |  | 141d82e70 | 142d72dc0 |  |
| ebb98074 |  | 141d7b220 | 1431b7f80 |  |
| 3d331e4d |  | 1456d7150 | 142e1c140 |  |
| 8f124fe4 |  | 142d5f850 | 142d5f960 |  |
| f7a42dfe |  |  | 1435fd4b0 |  |
| 86c8d65c |  |  | 143617e60 |  |
| 6ec5d5fd |  |  | 1435fd870 |  |
| 88cf5ee6 |  |  | 1434110f0 |  |
| 26ebbae4 |  |  | 143411090 |  |
| fb3abb06 |  |  | 143622eb0 |  |
| 70e3b51a |  |  | 140004380 |  |
| 6cafa949 |  |  | 143652190 |  |
| da421a3c |  |  | 143683ef0 |  |
| 62312050 |  |  | 14342a070 |  |
| 78f27d41 |  | 141c99690 | 1422d3870 |  |
| bc549100 |  | 142b1cd90 | 142b1cdd0 |  |
| 24ad2fd8 |  |  | 14373f330 |  |
| 882ca002 |  |  | 14264b850 |  |
| 9bf7ab80 |  |  | 142227cd0 |  |
| df3aa93b |  | 145955790 | 140004380 |  |
| 4e199e3e |  |  | 1422d3890 |  |
| 4d94295f |  |  | 142d012d0 |  |
| ef13043b |  |  | 1431ae5b0 |  |
| e62418ee |  |  | 1431ae550 |  |
| 0273a78d |  |  | 1431a5f40 |  |
| 09b55cc5 |  |  | 143184110 |  |
| 150cd7a5 |  | 145a9a600 | 142bd0160 |  |
| 4d71ca64 |  | 145b93960 | 142279690 |  |
| 585ff839 |  |  | 1423d5cb0 |  |
| dd32fbf7 |  |  | 1423d5a30 |  |
| 92e049e4 |  | 145ca7fb0 | 1423dbde0 |  |
| 10f5f143 |  |  | 1423dbf50 |  |
| 6762eea1 |  | 145ca7fd0 | 1423dc0e0 |  |
| 6ea03365 |  |  | 142675400 |  |
| 597a9acd |  |  | 143750e70 |  |
| 20b52615 |  |  | 14375aaa0 |  |
| 08bc3edb |  |  | 14275a410 |  |
| cff36e38 |  |  | 14375e180 |  |
| 692dad6e |  | 141dbe7b0 | 142851890 |  |
| 977c3c62 |  |  | 142853670 |  |
| 45b950ac |  | 145a3d000 | 142f205a0 | 141c398a0 |
| 4ffb9130 |  |  | 1421b9530 |  |
| 4306aad7 |  |  | 1437a2ba0 |  |
| 255915a8 |  | 14254a4b0 | 14254a560 |  |
| e4af0a65 |  |  | 140004380 |  |
| e4f0dcec |  |  | 1423d7fb0 |  |
| 7c8049b9 |  |  | 1424315d0 |  |
| 2e63a195 |  |  | 142912ef0 |  |
| 2f948805 |  |  | 143807100 |  |
| b24b75b1 |  |  | 140004380 |  |
| 1ce84e75 |  |  | 1422346f0 |  |
| 849469ee |  |  | 1435e4800 |  |
| 3dc38bd3 |  |  | 14244ced0 |  |
| 2072361e |  | 145ccbf20 |  |  |
| 70a66299 |  | 145955790 | 1438d18c0 |  |
| 124794d9 |  | 145791ac0 |  |  |
| 62a4aedc |  | 1457798e0 | 143a26670 |  |
| bc11d4e6 |  | 145d0a530 |  |  |
| bc292625 |  | 145802ee0 |  |  |
| bf339566 |  | 145a52d50 | 143aa2b40 |  |
| b7ef7543 |  | 145b3c870 | 143028450 |  |
| 9cd20512 |  | 14162b900 | 142b0b820 |  |
| 49c59306 |  | 143b0efc0 | 143b0f130 |  |
| 85372ae2 |  | 145bbd530 | 142bd22a0 |  |
| 05f96542 |  | 1458db690 | 1431b4970 |  |
| 54137826 |  | 145bef690 | 142bdcee0 |  |
| 666e2e33 |  | 145c3ed70 | 143b6eea0 |  |
| 747f98bf |  | 145c42810 | 145ef92e0 |  |
| fb5cb8f8 |  | 145c79da0 | 143b78470 |  |
| dfd975a5 |  | 143b74250 | 143b743e0 |  |
| f9da7f6f |  | 145c7cbd0 | 1435c4830 |  |
| 1ee0812b |  | 1456bde30 |  |  |
| 4f005ab4 |  | 145b3c900 | 143047e40 |  |
| 40eac531 |  | 145955790 |  |  |
| a330dcde |  | 140cbadd0 | 142673cd0 |  |
| c752f9ed |  | 1457b8020 | 14266cec0 |  |
| c957fd21 |  | 142bb5d50 |  |  |
| 21e944a0 |  | 14589eb10 |  |  |
| 56c2b8be |  | 14583da00 | 143b2cef0 |  |
| 0da544a2 |  | 141db3bf0 | 140004380 |  |
| 01c14589 |  | 141db73b0 | 140004380 |  |
| 0f0adcf0 |  | 141db3280 | 140004380 |  |
| 692973ea |  | 141d77e10 |  |  |
| e037c2ac |  | 145c3ada0 | 142f6dff0 |  |
| 14d0f1ac |  | 142b068a0 | 145ec2c80 |  |
| 113f50c8 |  | 141d32d90 | 145822b30 |  |
| 6608ea82 |  | 145bcf5e0 | 142f74380 |  |
| 44712871 |  | 145ab5f90 |  |  |
| f70b454e |  | 145c79e70 |  |  |
| 3a3ae31e |  | 142bb6340 |  |  |
| 5cb2c740 |  | 141db1b50 |  |  |
| be0da301 |  |  | 145c72230 |  |
| d2b0024e |  |  | 1421b94f0 |  |
| aa046da1 |  |  | 142cef670 |  |
| 81e8a474 |  |  | 143bb6a20 |  |
| 790f6b68 |  |  | 140004380 |  |
| d87ab0e3 |  |  | 145c3be40 |  |
| acdc8ba9 |  |  | 142670ca0 |  |
| 815d34a7 |  |  | 142670e70 |  |
| e6654255 |  |  | 143bb8f30 |  |
| 29cbcd90 |  |  | 1424cc2a0 |  |
| 8a533761 |  | 145a17640 | 14302a3a0 |  |
| 82c57c81 |  | 143759c80 |  |  |
| 2e218c03 |  | 145afbc00 | 1432e80b0 |  |
| ab4a1e54 |  | 145eb8430 | 142678480 |  |
| 04fefc11 |  | 1457273c0 |  |  |
| bc0623f5 |  | 145ab7cd0 |  |  |
| ea9c8516 |  | 1456fdce0 |  |  |
| d1147024 |  | 145bd4000 | 143c3df40 |  |
| 89998fbb |  | 145c11d90 | 142e86eb0 |  |
| 66f6e894 |  | 141993580 | 142785b10 |  |
| 9aae0bed |  | 1458e4740 | 143a6c400 |  |
| 37c77d05 |  | 145b59140 | 143c58720 |  |
| da912e15 |  | 141dd1cf0 |  |  |
| bc66ab3a |  | 141dd1bc0 |  |  |
| 5681bf32 |  | 143617680 |  |  |
| 45c6a749 |  | 145c183c0 | 14362d1f0 |  |
| d8f139fd |  | 145bdb510 | 1427867b0 |  |
| 1d897550 |  | 1433ac100 | 1433ac1f0 |  |
| 0d468d8d |  | 145d12080 | 142e421b0 |  |
| 5e1c5280 |  | 142860890 | 142861cc0 |  |
| b6600611 |  | 145c53590 | 143b6fe40 |  |
| ac566460 |  | 145cad4a0 | 1424a68c0 |  |
| e285774b |  | 1458dc880 | 143b6f130 |  |
| 3c58648a |  | 1457f5ae0 | 1436d2920 |  |
| 3bd32dcf |  | 141db3790 | 140004380 |  |
| bf168920 |  | 141db35d0 | 140004380 |  |
| 2edfd08f |  | 141db3950 | 140004380 |  |
| 6ad53742 |  | 141db3870 | 140004380 |  |
| f7e05752 |  | 141db36b0 | 140004380 |  |
| e7c893d7 |  | 141db3a30 | 140004380 |  |
| 5f4221d8 |  | 141db3b10 | 140004380 |  |
| 7a678659 |  | 145b54890 | 1435333f0 |  |
| 79cb530e |  | 143b43460 | 143b43a20 |  |
| 576326fa |  | 145b544a0 | 1421b92f0 |  |
| efd538a2 |  | 145b595f0 | 1421b9330 |  |
| 985f0113 |  | 145b59680 | 1421b9370 |  |
| b0ad3bd0 |  | 145b59710 | 1421b93b0 |  |
| 6ee79a66 |  | 145b7fd10 | 14286f970 |  |
| f4fba9c9 |  | 145b94a10 | 1429e5ff0 |  |
| a6fd6990 |  | 1430f73f0 |  |  |
| ddec860f |  | 143109f60 | 143109f70 |  |
| 8aa1e6c7 |  | 145bc9760 | 142f21d00 |  |
| 670737c4 |  | 145b3cea0 | 143c64250 |  |
| 12443b6c |  | 142eb08b0 | 140004380 |  |
| aa34c654 |  | 145be8f80 | 1434279f0 |  |
| 3b808b60 |  | 14599c3d0 | 142785bc0 |  |
| d2f56334 |  | 145b4a870 | 143c7c380 |  |
| 87d7c25d |  | 1424cc030 |  |  |
| 11cc2a37 |  | 145a2c4e0 | 142d060f0 |  |
| 1f0d15f5 |  | 145b6aec0 | 142d03e90 |  |
| ea6d9fc9 |  | 145979700 | 142d06440 |  |
| a229802a |  | 1459832e0 | 14373f2b0 |  |
| 849ab07e |  | 145d41220 |  |  |
| 43dd9eb0 |  | 145b6d3f0 |  |  |
| 83698af8 |  | 145c98430 | 142279800 |  |
| 580d4575 |  | 1458d77c0 | 143684310 |  |
| 2ef9abb8 |  | 141db3360 |  |  |
| 63d09c8a |  | 1459e0770 |  |  |
| c2a3ec6a |  | 145c08b10 |  |  |
| d51f31c4 |  | 145be7ee0 | 1424a81e0 |  |
| 5103241a |  | 145be7ef0 | 14354c0c0 |  |
| 04dad6c0 |  | 1458fa430 | 142d6e070 |  |
| 161823a7 |  | 1458fa4d0 | 143539a10 |  |
| abde1569 |  | 145c0efe0 | 143bb5820 |  |
| 490951a8 |  | 145955790 |  |  |
| 48c3d991 |  | 145bfada0 | 143b96b10 |  |
| 3d67f78a |  | 145bbb5f0 | 1424d2d40 |  |
| d56f8ca4 |  | 145c79de0 | 142b21530 |  |
| 96e0b1ea |  | 143ccbfb0 | 143c878a0 |  |
| a5db42f1 |  | 145bacc90 |  |  |
| c262f7a1 |  | 143a8db00 |  |  |
| 29122e3b |  | 1458ee0c0 |  |  |
| 56192f3c |  | 14583c5f0 |  |  |
| 3c95417e |  | 145b64880 |  |  |
| b45956dd |  | 14588ff80 | 142274840 |  |
| e782a671 |  | 145bf62f0 |  |  |
| e9ffe301 |  | 141e719a0 | 142d08150 |  |
| 62ddc97b |  | 145887940 |  |  |
| fec21796 |  | 145d9faf0 |  |  |
| 856b9e66 |  | 142bcc1d0 |  |  |
| e0a35d42 |  |  | 142762970 |  |
| b4a3675c |  |  | 142372810 |  |
| 30f0310a |  |  | 142aff010 |  |
| 3c733043 |  |  | 142c06130 |  |
| 6a1c9666 |  |  | 1424315f0 |  |
| 077394ac |  |  | 143cec7c0 |  |
| ae5fd4b0 |  |  | 1421b92a0 |  |
| ff0ee656 |  |  | 14266cec0 |  |
| fc19940e |  |  | 14227b7d0 |  |
| 9b18e81e |  |  | 142671110 |  |
| 6e30e990 |  |  | 142b39490 |  |
| b93d41be |  |  | 142b3b950 |  |
| 46abe78c |  |  | 142b3ccd0 |  |
| ccdf883a |  |  | 14373ef60 |  |
| 9328ff35 |  |  | 142d6dab0 |  |
| 00b6c5ed |  |  | 142550370 |  |
| 429b4d69 |  |  | 143cf00b0 |  |
| 867ee277 |  |  | 140004380 |  |
| 2941253a |  |  | 1422a33c0 |  |
| 9ffc646f |  |  | 142362770 |  |
| 1c071d81 |  |  | 143a8db30 |  |
| c6b307db |  |  | 143aa2f20 |  |
| be744272 |  |  | 143ae1160 |  |
| cfb9e207 |  |  | 14375a000 |  |
| dbdfd8f3 |  |  | 1422797c0 |  |
| 5959a381 |  |  | 1430482b0 |  |
| 4469bca2 |  |  | 1426b8570 |  |
| 30b2faf0 |  |  | 1421c1910 |  |
| 52d59c5d |  |  |  | 1421c6c80 |
| 59da177b |  |  |  | 1402b5760 |
| 2d5bc9fc |  |  |  | 140333c90 |
| 54283b57 |  |  |  | 140004380 |
| 95b099cd |  |  |  | 1406c3940 |
| 4a825a8b |  |  |  | 14067b730 |
| 1b02d5bb |  |  |  | 1405399f0 |
| 34e25b24 |  |  |  | 1435bb6a0 |
| 568ca1fa |  |  |  | 145534c80 |
| 00401185 |  |  |  | 142b417b0 |
| b898edd3 |  |  |  | (group) |
| cfa184d1 |  |  |  | 1404ab570 |
| 73f6b337 |  |  |  | 140ca3370 |
| 446b10e6 |  |  |  | 1405df580 |
| c685baf5 |  |  |  | 140a05770 |
| cc3ba53a |  |  |  | 14048ebe0 |
| 24f2c141 |  |  |  | 140b18e00 |
| 3d068a64 |  |  |  | 140470a10 |
| 11a85335 |  |  |  | 14048ebe0 |
| 2028175c |  |  |  | 141158300 |
| 4819bf6e |  |  |  | 140a2d5b0 |
| 50dd0ef5 |  |  |  | (group) |
| cd438623 |  |  |  | (group) |
| 2dcd15d9 |  |  |  | 143b2cd50 |
| a7b04034 |  |  |  | 140004380 |

## 6. Hidden strings
Many strings are stored scrambled: each byte is offset by a key that counts down, and is decoded just before use. A scan found 590 such loops and
decoded about 200 distinct strings. They label functions, listed in engine-labels.tsv (function, string). Some start late, so the first letters can be missing.
URLs with access tokens are left out on purpose.

- AI Dialogue Manager 0x141da2b70
- Ambient Bird Spawn Tunables 0x142078d90
- Boat Stay On Line Tunables 0x141dff8c0
- Boat Throttle Kick Tunables 0x141dff970
- Conversation Tunables 0x141e323e0
- Crowd Manager Tunables 0x141e32520
- Dispatch Tuning 0x141cdd460
- DownedStateTunables 0x141ddaa50
- Driver Personality 0x141e67b30
- Entity Component Tunables 0x141d2dbb0
- Flock Spawn Manager Tunables 0x142078e30
- Foliage Detector Tunables 0x141dacd70
- Formation movement 0x141dc1810
- Gameplay Components 0x141dfd1c0
- Hand Holding Tunables 0x141e85e10
- Horse Avoidance Tunables 0x141d8ca50
- Horse Collision Response Tunables 0x141d8c9b0
- Investigation Tasks 0x141d286d0
- LookAt Interest Manager 0x141ddf5d0
- Movement Events 0x141ad65a0
- Path Following Tunables 0x141dd0f00
- Ped Component Tuna 0x141c8c2d0
- Ped Component Tunables 0x141bea380
- Ped Event Scanner 0x141ad6870
- Ped Target Evaluator 0x141c9c5f0
- PedIntelligence 0x141c8c1a0
- Pickup Light Tunables 0x14202cd40
- Player Targetting 0x141c9c690
- Reaction Events 0x141ad67e0
- RealEstateTunables 0x141dbc710
- Relationship Tuni 0x141df0370
- Relationship Tuning 0x141df02d0
- Scavenger Dispatch Manager Tunables 0x141df0420
- Scenario Point Manager 0x141e71430
- ScriptedInteractableTunables 0x141dace10
- Tactical Analysis 0x141da28f0
- TransportAnalyseEntryExitTuneables 0x141d842a0
- TransportQueryHelpersTunables 0x141dc4b70
- TransportTransitionHelpersTunables 0x141de08e0
- Traversal Tasks 0x141cfc810
- Vehicle AI Tasks 0x141ba2c20
- Vehicle Public Transport Component 0x141d987d0
- Weapon Conductor 0x141f81fd0
- common:/data/cover/CoverGenerationTuning_Default.meta 0x141d0cc00
- common:/data/watertune.xml 0x142620140
- erGenerationTuning_Vehicle.meta 0x141d0cc00
- swapweapontunables 0x141d1eda0
- weaponControlGraphTuning 0x141db2630
## 7. Data structures
The exe carries descriptors for the structures it can load from data files. [C]
- game-structs.h: 15,693 structures, 72,003 fields with offset, type and size. About 35% of fields and 766 structures are named.
- game-enums.h: 2,421 enums, 33,745 values. About 13% named.
- Not included: structures that exist only in code, with no descriptor.
- Name spelling matters here: joaat of the exact PascalCase name. System, thread and pass names use lowercase.
- Structure prefixes seen: C, rage__fw, none. Enum types start with e.

Layout of a descriptor at S: +0x08 pointer P to the member block, +0x10 name hash, +0x14 size, +0x1A field offsets (u32 each).
Member block P: +1 count (u16), +3 record positions (u16 each). Name hash of a field is at P + 0x18 + position, then type (u8), subtype (u8).
The type codes were checked against the spacing between fields: 21,526 of 22,748 floats take 4 bytes, for example.
