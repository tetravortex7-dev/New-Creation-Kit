from pathlib import Path
import hashlib,sys
base=Path.home()/'Documents/CKPE-Load-Review/usage-ordered-trace-capacity/qa-capacity-20261225/offline-replay.py'
raw=base.read_bytes()
assert hashlib.sha256(raw).hexdigest()=='972cfd68293dbeb3aac31f723e3cadfcfd82ee378d99598d51b1f3986f3d966a'.lower()
text=raw.decode('utf-8')
start=text.index('        states={gen:[] for gen in accepted}')
end=text.index('if __name__=="__main__":')
text=text[:start]+'''        with open(sys.argv[1],'wb') as dst:
            write=lambda *values:dst.write(struct.pack('<'+'I'*len(values),*values))
            count=0
            for ix in range(1,n+1):
                ticks,gen,key,opt,flags,ep=event_at(ix);op=flags&255
                if gen not in accepted:continue
                assert op in (CTOR,ADD)
                size,ordinal,old=checkpoints.get(ix,(0xffffffff,0xffffffff,0))
                write(op,gen,key,opt,size,ordinal,old)
                count+=1
            write(0,count,len(accepted))
            token_by_code={code_tok(tok):tok for tok in range(1,k+1) if key_flags[tok]&4 and not key_alias[tok] and key_flags[tok]&3==1}
            count_rows=0;sum_counts=0
            for code,actual in can.blocks():
                gen=owner_map.get(code,0)
                if gen not in accepted:continue
                write(gen,len(actual))
                for has,cell,ref,cnt in actual:
                    assert has==1 and ref==0
                    write(token_by_code[cell],cnt)
                    count_rows+=1;sum_counts+=cnt
            write(0,count_rows,sum_counts)
            print(count,len(accepted),count_rows,sum_counts)
''' + text[end:]
exec(compile(text,str(base),'exec'),{'__name__':'__main__','__file__':str(base)})
