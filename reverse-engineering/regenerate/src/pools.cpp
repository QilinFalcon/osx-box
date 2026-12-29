// Pools: name hash and default count passed to the config lookup, then element size and the global that keeps the pool. Also component column -> pool.
#include <cstdio>
#include <cstdint>
#include <vector>
#include <map>
#include <set>
using namespace std;typedef uint64_t U;static vector<uint8_t> t(0x5f3f966),p(0x36cbac);static U tg(size_t i,int im){return 0x140001000+i+im+4+*(int32_t*)&t[i+im];}
struct P{uint32_t h;long def;uint32_t size;U global,fn;};
int main(){FILE*f=fopen("g.exe","rb");fseek(f,0x400,0);fread(t.data(),1,t.size(),f);fseek(f,0x6e03a00,0);fread(p.data(),1,p.size(),f);map<U,P> byG;vector<P> all;int calls=0;
for(size_t k=0;k+12<=p.size();k+=12){uint32_t a=*(uint32_t*)&p[k],e=*(uint32_t*)&p[k+4];if(!a||e>0x1000+t.size())continue;size_t s=a-0x1000,x=e-0x1000;
 for(size_t i=s;i+5<x;i++){if(t[i]!=0xe8||tg(i,1)!=0x1450cef40)continue;calls++;P q{0,-1,0,0,0x140000000ull+a};for(size_t j=i;j-->s&&j+48>i;){if(!q.h&&t[j]==0x41&&t[j+1]==0xb8)q.h=*(uint32_t*)&t[j+2];if(q.def<0&&t[j]==0x41&&t[j+1]==0xb9)q.def=*(int32_t*)&t[j+2];}
  for(size_t j=i+5;j+7<x&&j<i+0x120;j++){if(t[j]==0xe8&&tg(j,1)==0x1450cef40)break;if(!q.size&&t[j]==0x41&&t[j+1]==0xb8)q.size=*(uint32_t*)&t[j+2];if((t[j]&0xfb)==0x48&&t[j+1]==0x89&&(t[j+2]&0xc7)==5){q.global=tg(j,3);break;}}
  if(q.h){all.push_back(q);if(q.global)byG[q.global]=q;}}}
FILE*o=fopen("pools.tsv","w");for(auto&q:all)fprintf(o,"%08x\t%ld\t%x\t%llx\t%llx\n",q.h,q.def,q.size,q.global,q.fn);fclose(o);set<uint32_t> hs;for(auto&q:all)hs.insert(q.h);printf("config lookups %d, pools %zu, distinct names %zu, with global %zu\n",calls,all.size(),hs.size(),byG.size());
// registration lists: mov rcx,[table]; mov rax,[pool global]; mov rcx,[rcx+8*n] ... call [rax+0x18]
o=fopen("component-pools.tsv","w");for(auto R:vector<pair<U,int>>{{0x14abbeec0,3},{0x14abbdfd8,2},{0x14abbe018,4}}){int col=0,ok=0;for(size_t i=0;i+14<t.size();i++)if(t[i]==0x48&&t[i+1]==0x8b&&t[i+2]==0x0d&&tg(i,3)==R.first&&t[i+7]==0x48&&t[i+8]==0x8b&&t[i+9]==0x05){U g=tg(i+7,3);size_t m=i+14;int n=-1;if(t[m]==0x48&&t[m+1]==0x8b){if(t[m+2]==0x09)n=0;else if(t[m+2]==0x49)n=t[m+3]/8;else if(t[m+2]==0x89)n=*(int*)&t[m+3]/8;}if(n<0)continue;col++;auto it=byG.find(g);if(it!=byG.end())ok++;fprintf(o,"%d\t%d\t%llx\t%08x\t%x\t%ld\n",R.second,n,g,it!=byG.end()?it->second.h:0,it!=byG.end()?it->second.size:0,it!=byG.end()?it->second.def:-1);}printf("type %d: columns %d, pool known %d\n",R.second,col,ok);}}
