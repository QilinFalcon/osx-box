#include <cstdio>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <vector>
#include <map>
#include <unordered_map>
#include <algorithm>
using namespace std;typedef uint64_t U;static vector<uint8_t> t(0x5f3f966),d(0x622e00);const U TV=0x140001000,V=0x1467e2000;static U u64d(U a){return a>=V&&a+8<=V+d.size()?*(U*)&d[a-V]:0;}static uint32_t u32d(U a){return a>=V&&a+4<=V+d.size()?*(uint32_t*)&d[a-V]:0;}
static unordered_map<U,uint32_t> st;
static U tgt(size_t i,int im){return TV+i+im+4+*(int32_t*)&t[i+im];}
static uint32_t resolve(U a,int depth){if(a<TV||a>=TV+t.size()-80||depth>4)return 0;size_t i=a-TV;if(t[i]==0xe9)return resolve(a+5+*(int32_t*)&t[i+1],depth+1);for(size_t k=i;k<i+60;k++){if((t[k]&0xfb)==0x48&&(t[k+1]==0x8b||t[k+1]==0x8d)&&(t[k+2]&0xc7)==5){auto it=st.find(tgt(k,3));if(it!=st.end())return it->second;}if(k>i+3&&t[k]==0xcc&&t[k+1]==0xcc)break;}return 0;}
int main(){FILE*f=fopen("g.exe","rb");fseek(f,0x400,0);fread(t.data(),1,t.size(),f);fseek(f,0x67e0c00,0);fread(d.data(),1,d.size(),f);fclose(f);
struct M{U rec;int ty,sub;uint32_t h;};vector<M> ms;f=fopen("structs.tsv","r");char b[300];while(fgets(b,300,f)){if(b[0]=='S'){U a;uint32_t h;sscanf(b+2,"%llx %x",&a,&h);st[a]=h;}else{M m;int o,fl;sscanf(b+1,"%x %x %d %d %x %llx",&o,&m.h,&m.ty,&m.sub,&fl,&m.rec);ms.push_back(m);}}fclose(f);
unordered_map<U,uint32_t> w;// address written -> struct
for(size_t i=0;i+8<t.size();i++){if(t[i]==0x48&&t[i+1]==0x89&&(t[i+2]&0xc7)==5){U a=tgt(i,3);if(a<V||a>=V+d.size())continue;for(size_t k=i-1;k>i-40&&k>5;k--)if(t[k-4]==0xe8){U c=TV+k+1+*(int32_t*)&t[k-3];if(c<TV||c>=TV+t.size())continue;uint32_t h=resolve(c,0);if(h){w[a]=h;}break;}}}
FILE*o=fopen("links.tsv","w");int ns=0,ls=0,na=0,la=0,ne=0,le=0;map<int,int> eo;
for(auto&m:ms){if(m.ty==12){ns++;auto it=w.find(m.rec+0x24);if(it!=w.end()){ls++;fprintf(o,"%llx\tstruct\t%08x\n",m.rec,it->second);}}
 if(m.ty==13||m.ty==16){na++;for(int k=0x24;k<0x44;k++){U q=u64d(m.rec+k);if(q>=V&&q<V+d.size()&&u32d(q+0x18)==0x063fa3f2){la++;int ty=d[q+0x1c-V],su=d[q+0x1d-V];auto it=w.find(q+0x24);fprintf(o,"%llx\tarray\t%d/%d\t%08x\n",m.rec,ty,su,it!=w.end()?it->second:0);break;}}}
 if(m.ty==14||m.ty==15){ne++;if(ne<6){printf("enum rec %llx:",m.rec);for(int k=0x18;k<0x50;k+=4)printf(" %08x",u32d(m.rec+k));puts("");}for(int k=0x20;k<0x44;k++){U q=u64d(m.rec+k);if(q>V&&q<V+d.size()&&(q>>32)==1){le++;eo[k]++;fprintf(o,"%llx\tenum\t%llx\n",m.rec,q);break;}}}}
printf("struct %d linked %d | array %d linked %d | enum %d linked %d\n",ns,ls,na,la,ne,le);for(auto&x:eo)printf(" +%x:%d",x.first,x.second);puts("");}
