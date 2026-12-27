#![forbid(unsafe_code)]

use ck_store::FormHandle;
use std::collections::HashMap;
use std::num::NonZeroU32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    Capture(u64),
    Registry { store: u64, session: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Identity {
    source: Source,
    slot: u64,
    generation: NonZeroU32,
}

impl Identity {
    pub fn capture(capture: u64, slot: u64, generation: NonZeroU32) -> Self {
        Self {
            source: Source::Capture(capture),
            slot,
            generation,
        }
    }

    pub fn from_form(form: FormHandle) -> Option<Self> {
        Some(Self {
            source: Source::Registry {
                store: form.store_id().raw(),
                session: form.session_generation().raw(),
            },
            slot: u64::from(form.slot_index()),
            generation: form.slot_generation().as_non_zero()?,
        })
    }

    pub fn source(self) -> Source {
        self.source
    }
    pub fn slot(self) -> u64 {
        self.slot
    }
    pub fn generation(self) -> NonZeroU32 {
        self.generation
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub cell: Identity,
    pub reference: Option<Identity>,
    pub count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gap {
    UnknownOrigin,
    MissingEvents,
    UnclassifiedOperation,
    UnverifiedRemove {
        cell: Identity,
        argument: Option<Identity>,
    },
    UnverifiedCopy {
        source: Identity,
    },
    UnverifiedClear,
    UnverifiedSpecial {
        cell: Identity,
        argument: Option<Identity>,
    },
    MixedRowLookup,
    InconsistentChange,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Known(Vec<Row>),
    Partial(Gap),
    Deleted,
    Destroyed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    WrongSource,
    UnseenOwner,
    StaleGeneration,
    AlreadyLive,
    NotLive,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    ConstructEmpty,
    ObserveExisting,
    OrdinaryAdd {
        cell: Identity,
        argument: Option<Identity>,
    },
    RemoveOne {
        cell: Identity,
    },
    CopyRowsFrom {
        source: Identity,
    },
    ClearRows,
    MoveOneUse {
        from: Identity,
        to: Identity,
    },
    Special {
        cell: Identity,
        argument: Option<Identity>,
        observed_after: Option<Vec<Row>>,
    },
    Snapshot(Vec<Row>),
    Incomplete(Gap),
    Delete,
    Destroy,
}

#[derive(Debug)]
pub struct Usage {
    source: Source,
    owners: HashMap<u64, (NonZeroU32, State, Lookup)>,
}

impl Usage {
    pub fn new(source: Source) -> Self {
        Self {
            source,
            owners: HashMap::new(),
        }
    }

    fn identity(&self, id: Identity) -> Result<(), Error> {
        if id.source == self.source {
            Ok(())
        } else {
            Err(Error::WrongSource)
        }
    }

    fn optional(&self, id: Option<Identity>) -> Result<(), Error> {
        id.map(|id| self.identity(id)).transpose().map(|_| ())
    }

    pub fn state(&self, owner: Identity) -> Result<&State, Error> {
        self.identity(owner)?;
        let (generation, state, _) = self.owners.get(&owner.slot).ok_or(Error::UnseenOwner)?;
        if *generation == owner.generation {
            Ok(state)
        } else {
            Err(Error::StaleGeneration)
        }
    }

    fn live(&self, owner: Identity) -> Result<&State, Error> {
        match self.state(owner)? {
            State::Deleted | State::Destroyed => Err(Error::NotLive),
            state => Ok(state),
        }
    }

    fn rows(&self, rows: &[Row]) -> Result<(), Error> {
        for row in rows {
            self.identity(row.cell)?;
            self.optional(row.reference)?;
        }
        Ok(())
    }

    fn gap(&self, gap: Gap) -> Result<(), Error> {
        match gap {
            Gap::UnverifiedRemove { cell, argument }
            | Gap::UnverifiedSpecial { cell, argument } => {
                self.identity(cell)?;
                self.optional(argument)
            }
            Gap::UnverifiedCopy { source } => self.identity(source),
            _ => Ok(()),
        }
    }

    pub fn apply(&mut self, owner: Identity, event: Event) -> Result<(), Error> {
        self.identity(owner)?;
        if matches!(event, Event::ConstructEmpty | Event::ObserveExisting) {
            if let Some((generation, state, _)) = self.owners.get(&owner.slot) {
                if owner.generation <= *generation {
                    return Err(Error::StaleGeneration);
                }
                if !matches!(state, State::Destroyed) {
                    return Err(Error::AlreadyLive);
                }
            }
            let state = if event == Event::ConstructEmpty {
                State::Known(vec![])
            } else {
                State::Partial(Gap::UnknownOrigin)
            };
            self.owners
                .insert(owner.slot, (owner.generation, state, Lookup::default()));
            return Ok(());
        }
        if matches!(event, Event::Destroy) {
            if self.state(owner)? == &State::Destroyed {
                return Err(Error::NotLive);
            }
        } else {
            self.live(owner)?;
        }
        let replacement = match event {
            Event::Snapshot(rows) => {
                self.rows(&rows)?;
                Some(State::Known(rows))
            }
            Event::Special {
                cell,
                argument,
                observed_after,
            } => {
                self.identity(cell)?;
                self.optional(argument)?;
                Some(if let Some(rows) = observed_after {
                    self.rows(&rows)?;
                    State::Known(rows)
                } else {
                    State::Partial(Gap::UnverifiedSpecial { cell, argument })
                })
            }
            Event::CopyRowsFrom { source } => {
                let state = self.live(source)?;
                if owner == source {
                    return Ok(());
                }
                Some(state.clone())
            }
            Event::ClearRows => Some(State::Known(vec![])),
            Event::Incomplete(gap) => {
                self.gap(gap)?;
                Some(State::Partial(gap))
            }
            Event::Delete => Some(State::Deleted),
            Event::Destroy => Some(State::Destroyed),
            Event::OrdinaryAdd { cell, argument } => {
                self.identity(cell)?;
                self.optional(argument)?;
                return self.add_lookup(owner, cell);
            }
            Event::RemoveOne { cell } => {
                self.identity(cell)?;
                return self.edit(owner, |rows| remove(rows, cell).map(|_| ()));
            }
            Event::MoveOneUse { from, to } => {
                self.identity(from)?;
                self.identity(to)?;
                return self.edit(owner, |rows| {
                    if from == to {
                        return match first(rows, from)? {
                            Some(i) if rows[i].count > 0 => Ok(()),
                            _ => Err(Gap::InconsistentChange),
                        };
                    }
                    if !remove(rows, from)? {
                        return Err(Gap::InconsistentChange);
                    }
                    add(rows, to)
                });
            }
            Event::ConstructEmpty | Event::ObserveExisting => unreachable!(),
        };
        if let Some(state) = replacement {
            let entry = self.owners.get_mut(&owner.slot).unwrap();
            entry.1 = state;
            entry.2 = Lookup::default();
        }
        Ok(())
    }

    fn edit(
        &mut self,
        owner: Identity,
        f: impl FnOnce(&mut Vec<Row>) -> Result<(), Gap>,
    ) -> Result<(), Error> {
        let entry = self.owners.get_mut(&owner.slot).unwrap();
        entry.2 = Lookup::default();
        let state = &mut entry.1;
        if let State::Known(rows) = state {
            if let Err(gap) = f(rows) {
                *state = State::Partial(gap);
            }
        }
        Ok(())
    }
}

fn first(rows: &[Row], cell: Identity) -> Result<Option<usize>, Gap> {
    let index = rows.iter().position(|row| row.cell == cell);
    if index.is_some_and(|i| rows[i].reference.is_some()) {
        Err(Gap::MixedRowLookup)
    } else {
        Ok(index)
    }
}

fn add(rows: &mut Vec<Row>, cell: Identity) -> Result<(), Gap> {
    match first(rows, cell)? {
        Some(i) => rows[i].count = rows[i].count.wrapping_add(1),
        None => rows.push(Row {
            cell,
            reference: None,
            count: 1,
        }),
    }
    Ok(())
}

fn remove(rows: &mut Vec<Row>, cell: Identity) -> Result<bool, Gap> {
    let Some(i) = first(rows, cell)? else {
        return Ok(false);
    };
    match rows[i].count {
        0 => return Err(Gap::InconsistentChange),
        1 => {
            rows.remove(i);
        }
        _ => rows[i].count -= 1,
    }
    Ok(true)
}

#[derive(Debug, Default)]
struct Lookup {
    last: Option<usize>,
    index: Option<Box<HashMap<Identity, usize>>>,
}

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
                    lookup.last = Some(i);
                }
                None => {
                    let i = rows.len();
                    rows.push(Row {
                        cell,
                        reference: None,
                        count: 1,
                    });
                    lookup.last = Some(i);
                    if let Some(index) = lookup.index.as_mut() {
                        index.insert(cell, i);
                    }
                }
            }
        }
        Ok(())
    }
}

impl Lookup {
    fn position(&mut self, rows: &[Row], cell: Identity) -> Option<usize> {
        if let Some(i) = self.last {
            if rows.get(i).is_some_and(|row| row.cell == cell) {
                return Some(i);
            }
        }
        if self.index.is_none() && rows.len() >= 128 {
            let mut map = HashMap::with_capacity(rows.len());
            for (i, row) in rows.iter().enumerate() {
                map.entry(row.cell).or_insert(i);
            }
            self.index = Some(Box::new(map));
        }
        if let Some(map) = &self.index {
            return map.get(&cell).copied();
        }
        rows.iter().position(|row| row.cell == cell)
    }
}
