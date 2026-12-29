// who calls resource->GetGPUVirtualAddress: ID3D12Resource slot 11 (+0x58)
const cp=require('child_process');const o=cp.execSync("node slotcall.js 58 2>/dev/null | wc -l").toString();console.log('calls through +0x58 (any object):',o.trim());
