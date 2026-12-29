const fs=require('fs');const p=__dirname+'/../RENDER-PIPELINE.md';let s=fs.readFileSync(p,'utf8');
s=s.replace("| 18 | separate small path | none live |","| 18 | separate small path | view 40 |").replace("lights 5, 7, 9, 10 |","all local shadow lights with a non-zero face mask |");
s+="\n## 23. A second scene: walking at night\nCaptures `frames/night-walk.txt` and `frames/night-stand.txt`, same save, later in-game time. Two frames each.\n- Same frame structure. Extra passes 21, 68 and 71 were active compared with the first capture.\n- Command totals over two frames, first capture against night: dispatch 1,647 / 2,518, mesh draws 1,346 / 2,348, indirect 10,447 / 10,670, plain draws 1,033 / 245, empty indirect 7,714 / 5,861. [C]\n";
s=s.replace("Driving, interiors and night are not captured.","Night on foot is captured (section 23). Driving and interiors are not.");
fs.writeFileSync(p,s);
