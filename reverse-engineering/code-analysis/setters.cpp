// Component descriptors: functions that store a pool address for one global component slot, the vtables holding them, and the small getters beside them.
#include <cstdio>
#include <cstdint>
#include <cstring>
#include <vector>
#include <unordered_map>
using namespace std;typedef uint64_t U;static vector<uint8_t> t(0x5f3f966),r(0x8a0c0c);static uint8_t*T(U a){return a>=0x140001000&&a+16<0x140001000+t.size()?&t[a-0x140001000]:0;}
int main(){FILE*f=fopen("g.exe","rb");fseek(f,0x400,0);fread(t.data(),1,t.size(),f);fseek(f,0x5f3fe00,0);fread(r.data(),1,r.size(),f);unordered_map<U,int> slot;for(size_t i=0;i+0x31<t.size();i++)if(t[i]==0x89&&t[i+1]==0xd0&&t[i+2]==0x48&&t[i+3]==0x8d&&t[i+4]==0x15&&0x140001000+i+9+*(int32_t*)&t[i+5]==0x14abbf3b0&&t[i+16]==0x0f&&t[i+17]==0xb6){int m=t[i+18]>>6;slot[0x140001000+i]=m==1?(int8_t)t[i+20]:*(int*)&t[i+20];}
printf("setters %zu\n",slot.size());int n=0;for(size_t i=0;i+8<=r.size();i+=8){auto it=slot.find(*(U*)&r[i]);if(it==slot.end())continue;n++;if(n<=6||n%60==0){printf("slot %x at rdata %llx:",it->second-0x38,(U)(0x145f41000+i));for(int k=-10;k<6;k++){U q=*(U*)&r[i+8*k];auto c=T(q);printf(" [%d]%llx",k,q);if(c&&c[0]==0xb8)printf("=ret %x",*(uint32_t*)(c+1));}puts("");}}printf("vtable entries %d\n",n);}
