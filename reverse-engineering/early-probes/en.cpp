#include <cstdio>
#include <cstdint>
#include <cstring>
#include <cctype>
#include <string>
#include <vector>
#include <set>
using namespace std;typedef uint64_t U;static vector<uint8_t> d(0x622e00),r(0x8a0c0c);static uint8_t*at(U a,int n){if(a>=0x1467e2000&&a+n<=0x1467e2000+d.size())return &d[a-0x1467e2000];if(a>=0x145f41000&&a+n<=0x145f41000+r.size())return &r[a-0x145f41000];return 0;}
int main(){FILE*f=fopen("g.exe","rb");fseek(f,0x67e0c00,0);fread(d.data(),1,d.size(),f);fseek(f,0x5f3fe00,0);fread(r.data(),1,r.size(),f);fclose(f);
set<U> E;f=fopen("links.tsv","r");char b[200];while(fgets(b,200,f)){U a,e;if(sscanf(b,"%llx\tenum\t%llx",&a,&e)==2)E.insert(e);}fclose(f);FILE*o=fopen("enums.tsv","w");int named=0,n=0,vals=0,bad=0;
for(U e:E){auto p=at(e,40);if(!p){bad++;continue;}U a=*(U*)p,s=*(U*)(p+8);uint32_t h=*(uint32_t*)(p+0x18);int c=*(uint16_t*)(p+0x1c),fl=*(uint16_t*)(p+0x1e);n++;fprintf(o,"E\t%llx\t%08x\t%d\t%x\n",e,h,c,fl);if(s)named++;for(int i=0;i<c;i++){auto q=at(a+12*i,12);if(!q){bad++;break;}string nm;if(s){auto z=at(s+8*i,8);if(z){auto w=at(*(U*)z,64);if(w)for(int k=0;k<63&&isprint(w[k]);k++)nm+=w[k];}}vals++;fprintf(o,"\t%08x\t%lld\t%s\n",*(uint32_t*)q,*(long long*)(q+4),nm.c_str());}}
printf("enums %d with text %d values %d bad %d\n",n,named,vals,bad);}
