// Lists component lookup functions. Typed: checks one object type and reads a fixed column. Any-type: uses the per-type column map.
#include <cstdio>
#include <cstdint>
#include <cstring>
#include <vector>
#include <map>
#include <set>
using namespace std;static vector<uint8_t> t(0x5f3f966),p(0x36cbac);typedef uint64_t U;
int main(){FILE*f=fopen("g.exe","rb");fseek(f,0x400,0);fread(t.data(),1,t.size(),f);fseek(f,0x6e03a00,0);fread(p.data(),1,p.size(),f);map<U,int> calls;for(size_t i=0;i+5<t.size();i++)if(t[i]==0xe8||t[i]==0xe9){U q=0x140001000+i+5+*(int32_t*)&t[i+1];if(q>=0x140001000&&q<0x145f41000)calls[q]++;}
FILE*o=fopen("components.tsv","w");map<int,set<int>> byType;map<int,U> tableOf;int typed=0,any=0;map<int,int> anySlot;
for(size_t i=0;i+0x80<t.size();i++){U at=0x140001000+i;
 // typed: mov eax,ecx; and eax,0x3e0000; cmp eax,type<<17; jne
 if(t[i]==0x89&&t[i+1]==0xc8&&t[i+2]==0x25&&*(uint32_t*)&t[i+3]==0x3e0000){int type=-1;size_t k=i+7;if(t[k]==0x3d){type=*(uint32_t*)&t[k+1]>>17;k+=5;}else if(t[k]==0x85&&t[k+1]==0xc0){type=0;k+=2;}else continue;int col=-1;U tab=0;for(size_t q=k;q<k+0x40;q++){if(t[q]==0x0f&&t[q+1]==0xaf&&t[q+2]==0x0d&&!tab)tab=0x140001000+q+7+*(int32_t*)&t[q+3];if(col<0&&t[q]==0x83&&t[q+1]==0xc1)col=t[q+2];if(col<0&&t[q]==0x81&&t[q+1]==0xc1)col=*(int*)&t[q+2];if(col<0&&t[q]==0xff&&t[q+1]==0xc1)col=1;if(t[q]==0x0f&&t[q+1]==0xb7){if(col<0)col=0;break;}}
  if(col<0||!tab)continue;bool ret=false;for(size_t q=k;q<i+0x70;q++)if(t[q]==0xc3){ret=true;break;}typed++;byType[type].insert(col);tableOf[type]=tab;fprintf(o,"typed\t%llx\t%d\t%d\t%d\n",at,type,col,calls[at]);}
 // any type: mov eax,0x511; lea rdx,[table]; bextr
 if(t[i]==0xb8&&*(uint32_t*)&t[i+1]==0x511&&t[i+5]==0x48&&t[i+6]==0x8d){int slot=-1;for(size_t q=i+12;q<i+0x40;q++)if(t[q]==0x0f&&t[q+1]==0xb6||t[q]==0xb6){size_t m=q+(t[q]==0x0f?2:1);if((t[m]>>6)==1)slot=(int8_t)t[m+1];else if((t[m]>>6)==2)slot=*(int*)&t[m+1];break;}if(slot>=0x60&&slot<0x240){any++;anySlot[slot-0x60]++;fprintf(o,"any\t%llx\t-\t%d\t%d\n",at,slot-0x60,calls[at]);}}}
printf("typed lookups %d, any-type lookups %d for %zu components\n",typed,any,anySlot.size());for(auto&x:byType)printf(" type %d: %zu columns (max %d) table %llx\n",x.first,x.second.size(),*x.second.rbegin(),tableOf[x.first]);}
