import sys,re,collections
from lxml import etree as E
IH='http://www.nhantokhai.gdt.gov.vn/xslt'
def s(x):
    if isinstance(x,list):
        if not x: return ''
        x=x[0]
        return x if isinstance(x,str) else ''.join(x.itertext())
    if isinstance(x,bool): return str(x).lower()
    if isinstance(x,float): return '%d'%x if x==int(x) else repr(x)
    return str(x)
names='timeToString kyTinhThueTruMot stringDatetime kyTinhThue formatNumber DocTienBangChu getKHBM getTenCT getTTThayDoi getTinh getHuyen stringDatetimeTEM breakWord kyTinhThue_hddt getTenNganCT getMaCTcapTren getTenUpperCT toFormatDecimal toFormatDecimall getTenPLP getTenBVMT getTenGhiChuBC26 getTenTN toEnglishCashUSD sumNumber formatVar showTenPlucTheoNam'.split()
for u in [IH,'seatechit.ihtkk.tool.utils.FunctionXSLT','vn.com.seatechit.genxmlservice.taxviewpdf.FunctionXSLT','vn.com.seatech.ihtkk.core.nnt.utils.FunctionXSLT','seatechit.ihtkk.tool.FunctionXSLT']:
    ns=E.FunctionNamespace(u)
    for n in names: ns[n]=(lambda n:lambda c,*a:'%s(%s)'%(n,'|'.join(s(x) for x in a)))(n)
def flat(e,o):
    o.append('<'+E.QName(e).localname+' '+' '.join('%s=%s'%(E.QName(k).localname,' '.join(v.split())) for k,v in sorted(e.attrib.items())))
    def t(x):
        x=' '.join((x or '').replace('\u200b','').split())
        if x: o.append(x)
    t(e.text)
    for c in e:
        if isinstance(c.tag,str): flat(c,o)
        t(c.tail)
    o.append('>')
ok=bad=fail=0;why=collections.Counter();elems=0;ex=[]
P=E.XMLParser(remove_blank_text=True,huge_tree=True)
for l in open('/home/claude/work/t/list.txt'):
    p,x,o=l.rstrip('\n').split('\t')
    try:
        r=E.XSLT(E.parse('/home/claude/work/low/'+p))(E.parse(x,P))
        ref=[]
        b=str(r)
        b=re.sub(r'^<\?xml.*?\?>','',b); b=re.sub(r'<!DOCTYPE[^>]*>','',b)
        flat(E.fromstring('<R>'+b+'</R>',E.XMLParser(huge_tree=True)),ref)
    except Exception as e:
        fail+=1; why[str(e)[:90]]+=1; continue
    m=[]
    try: flat(E.parse(o,E.XMLParser(huge_tree=True)).getroot(),m)
    except Exception as e: bad+=1; ex.append((p,x,'MY '+str(e)[:80])); continue
    elems+=len(ref)
    if ref==m: ok+=1
    else:
        bad+=1
        i=next((i for i,(a,b) in enumerate(zip(ref,m)) if a!=b),min(len(ref),len(m)))
        ex.append((p,x,'REF',ref[max(0,i-1):i+2],'MY',m[max(0,i-1):i+2]))
print('khớp',ok,'lệch',bad,'libxslt lỗi',fail,'mục so',elems)
for w in why.most_common(12): print(w)
for e in ex[:int(sys.argv[1]) if len(sys.argv)>1 else 12]: print(e)
