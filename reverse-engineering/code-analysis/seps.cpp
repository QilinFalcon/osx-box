#include <cstdio>
#include <cstdint>
#include <cstring>
#include <cstdlib>
#include <string>
#include <vector>
#include <unordered_set>
using namespace std;typedef uint32_t u;static u A(u h,const char*s){for(;*s;s++){h+=(uint8_t)*s;h+=h<<10;h^=h>>6;}return h;}static u F(u h){h+=h<<3;h^=h>>11;h+=h<<15;return h;}
int main(int c,char**v){unordered_set<u> H;char b[200];FILE*f=fopen(v[1],"r");while(fgets(b,200,f))H.insert(strtoul(b,0,16));fclose(f);for(int k=2;k<4;k++){vector<string>W;f=fopen(v[k],"r");while(fgets(b,200,f)&&W.size()<3000){b[strcspn(b," \n")]=0;W.push_back(b);}fclose(f);printf("%s chance %.1f:",v[k],W.size()*(double)W.size()*H.size()/4294967296.);for(const char*sep:{" ","_",""," - ","-","::",".","/",": "}){int n=0;string ex;for(auto&a:W){u h=A(A(0,a.c_str()),sep);for(auto&d:W)if(H.count(F(A(h,d.c_str()))))if(++n<=4)ex+=a+sep+d+"; ";}printf(" ['%s' %d %s]",sep,n,ex.c_str());}puts("");}}
