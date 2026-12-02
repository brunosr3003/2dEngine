import base64, json, subprocess, sys
def u(b): return base64.urlsafe_b64encode(b).rstrip(b'=').decode()
def jws(folha):
    h = {"alg":"ES256","x5c":[open(folha+".b64").read(), open("meio.b64").read(), open("raiz.b64").read()]}
    p = {"transactionId":"2000000123456789","originalTransactionId":"2000000123456789","bundleId":"com.brunji.tempest","productId":"tp_pacote_2","type":"Consumable","environment":"Sandbox","purchaseDate":1796000000000,"quantity":1}
    si = u(json.dumps(h,separators=(',',':')).encode()) + "." + u(json.dumps(p,separators=(',',':')).encode())
    der = subprocess.run(["openssl","dgst","-sha256","-sign","folha.key"], input=si.encode(), capture_output=True, check=True).stdout
    # DER SEQUENCE{INTEGER r, INTEGER s} -> r||s (32 bytes each)
    i = 2 if der[1] < 0x80 else 3
    def inteiro(i):
        assert der[i] == 2; n = der[i+1]; v = der[i+2:i+2+n]; return v, i+2+n
    r, i = inteiro(i); s, _ = inteiro(i)
    rs = r.lstrip(b'\0').rjust(32, b'\0') + s.lstrip(b'\0').rjust(32, b'\0')
    return si + "." + u(rs)
open(sys.argv[1]+"/transacao.jws","w").write(jws("folha"))
open(sys.argv[1]+"/sem_oid.jws","w").write(jws("sem"))
