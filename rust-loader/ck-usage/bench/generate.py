import pathlib,subprocess
root=pathlib.Path(__file__).resolve().parent.parent
dst=root/'examples'/'usage_bench_generated'
dst.mkdir(parents=True,exist_ok=False)
base=subprocess.check_output(['git','show','8ffe2c77345e07bfe111969d3c4173c2a42d51df:rust-loader/ck-usage/src/lib.rs'],cwd=root).decode().replace('\r\n','\n')
def replace(s,a,b):
    assert s.count(a)==1,(a,s.count(a))
    return s.replace(a,b)
def variant(cache,index):
    s=base
    s=replace(s,'(NonZeroU32, State)>','(NonZeroU32, State, Lookup)>')
    s=replace(s,'let (generation, state) = self.owners','let (generation, state, _) = self.owners')
    s=replace(s,'Some((generation, state))','Some((generation, state, _))')
    s=replace(s,'(owner.generation, state));','(owner.generation, state, Lookup::default()));')
    s=replace(s,'self.owners.get_mut(&owner.slot).unwrap().1 = state;', '''let entry = self.owners.get_mut(&owner.slot).unwrap();
            entry.1 = state;
            entry.2 = Lookup::default();''')
    s=replace(s,'return self.edit(owner, |rows| add(rows, cell));','return self.add_lookup(owner, cell);')
    s=replace(s,'let state = &mut self.owners.get_mut(&owner.slot).unwrap().1;','''let entry = self.owners.get_mut(&owner.slot).unwrap();
        entry.2 = Lookup::default();
        let state = &mut entry.1;''')
    s+= '''
#[derive(Debug, Default)]
struct Lookup {
''' + ('    last: Option<usize>,\n' if cache else '')+('    index: Option<Box<HashMap<Identity, usize>>>,\n' if index else '')+ '''}

impl Usage {
    fn add_lookup(&mut self, owner: Identity, cell: Identity) -> Result<(), Error> {
        let entry = self.owners.get_mut(&owner.slot).unwrap();
        if let State::Known(rows) = &mut entry.1 {
            let lookup = &mut entry.2;
            let position = lookup.position(rows, cell);
            match position {
                Some(i) if rows[i].reference.is_some() => {
                    entry.1 = State::Partial(Gap::MixedRowLookup);
                    entry.2 = Lookup::default();
                }
                Some(i) => {
                    rows[i].count = rows[i].count.wrapping_add(1);
''' + ('                    lookup.last = Some(i);\n' if cache else '')+ '''                }
                None => {
                    let i = rows.len();
                    rows.push(Row { cell, reference: None, count: 1 });
''' + ('                    lookup.last = Some(i);\n' if cache else '') + ('''                    if let Some(index) = lookup.index.as_mut() {
                        index.insert(cell, i);
                    }
''' if index else '')+ '''                }
            }
        }
        Ok(())
    }

    pub fn lookup_memory(&self) -> (usize,usize,usize) {
        let mut capacity=0;
        let mut lists=0;
''' + ('''        for (_,_,lookup) in self.owners.values(){
            if let Some(map) = &lookup.index{
                lists+=1;
                capacity+=map.capacity();
            }
        }
''' if index else '')+ '''        (std::mem::size_of::<Lookup>(),lists,capacity)
    }
}

impl Lookup {
    fn position(&mut self, rows: &[Row], cell: Identity) -> Option<usize> {
''' + ('''        if let Some(i) = self.last {
            if rows.get(i).is_some_and(|row| row.cell == cell) {
                return Some(i);
            }
        }
''' if cache else '')+ ('''        if self.index.is_none() && rows.len() >= 128 {
            let mut map = HashMap::with_capacity(rows.len());
            for (i,row) in rows.iter().enumerate() {
                map.entry(row.cell).or_insert(i);
            }
            self.index = Some(Box::new(map));
        }
        if let Some(map) = &self.index {
            return map.get(&cell).copied();
        }
''' if index else '')+ '''        rows.iter().position(|row| row.cell == cell)
    }
}
'''
    return s
(dst/'baseline.rs').write_text(base+'\nimpl Usage { pub fn lookup_memory(&self)->(usize,usize,usize){(0,0,0)} }\n',encoding='utf8')
for name,cache,index in [('cache',True,False),('index',False,True),('combo',True,True)]:
    (dst/(name+'.rs')).write_text(variant(cache,index),encoding='utf8')
(dst/'main.rs').write_text((root/'bench'/'benchmark.rs.txt').read_text(),encoding='utf8')
