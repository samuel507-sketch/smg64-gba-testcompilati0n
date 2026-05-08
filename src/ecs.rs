//! Contains the implementation of the ECS (Entity Component System).
//!
//! Entities in SM64 GBA are not single objects. Instead, they are an `Id<Entity>` which is tied to many components of different
//! types, stored in `Store`s. For example: `Pos` (position), `Vel` (velocity), `Player` (controlled by the player), and `Figure`
//! (is rendered by the graphics code) are all examples of components.
//!
//! See `scene.rs` for examples of its use. In particular, the use of the `make_ecs!` macro.
//!
//! Code in this file is intended to be generic and doesn't refer to specific features of SM64 GBA. Hence, it could easily be
//! reused in other games.

use core::{
    fmt,
    marker::PhantomData,
    mem::{MaybeUninit, size_of},
    num::NonZeroU8,
};

// TODO: Make `Mask` an associated type of `Component` to allow for different mask sizes for each component
type Mask = u32;

pub struct Id<T: Storable>(NonZeroU8, T::Gen, PhantomData<T>);

impl<T: Storable> Copy for Id<T> {}
impl<T: Storable> Clone for Id<T> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
impl<T: Storable> PartialEq for Id<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0 && self.1 == other.1
    }
}
impl<T: Storable> fmt::Debug for Id<T>
where
    T::Gen: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:?}", (&self.0, &self.1))
    }
}

impl<T: Storable> Id<T> {
    #[inline]
    fn new(idx: usize, g: T::Gen) -> Self {
        debug_assert!(idx <= 254);
        // SAFETY: Checked in debug mode
        unsafe { Self(NonZeroU8::new_unchecked(idx as u8 + 1), g, PhantomData) }
    }

    #[inline]
    pub fn idx(&self) -> usize {
        self.0.get() as usize - 1
    }

    #[inline]
    fn generation(&self) -> T::Gen {
        self.1
    }
}

pub struct Store<C: Storable>
where
    [(); C::MAX]:,
{
    bitmap: Mask,
    comps: [MaybeUninit<C>; C::MAX],
}

impl<C: Storable> Default for Store<C>
where
    [(); C::MAX]:,
{
    #[inline]
    fn default() -> Self {
        Self {
            bitmap: 0,
            comps: MaybeUninit::<[C; C::MAX]>::uninit().into(),
        }
    }
}

impl<C: Storable> Store<C>
where
    [(); C::MAX]:,
{
    #[allow(dead_code)]
    const WITNESS_MASK_LIMIT: () = assert!(C::MAX <= size_of::<Mask>() * 8);

    pub fn len(&self) -> usize {
        self.bitmap.count_ones() as usize
    }

    #[inline]
    fn insert(&mut self, comp: C) -> usize {
        let _ = Self::WITNESS_MASK_LIMIT;

        let free_idx = (0..C::MAX).find(|i| self.bitmap & (1 << i) == 0);
        if let Some(free_idx) = free_idx {
            self.comps[free_idx].write(comp);
            self.bitmap |= 1 << free_idx;
            free_idx
        } else {
            panic!(
                "No space to insert a new `{}` component",
                core::any::type_name::<C>(),
            );
        }
    }

    #[inline]
    #[track_caller]
    pub fn remove(&mut self, idx: usize) -> Option<C> {
        let _ = Self::WITNESS_MASK_LIMIT;

        let mask = 1 << idx as u32;
        if self.bitmap & mask != 0 {
            self.bitmap ^= mask;
            // SAFETY: We've just checked inhabitance
            unsafe { Some(self.comps[idx].assume_init_read()) }
        } else {
            None
        }
    }

    #[inline]
    pub unsafe fn get(&self, id: Id<C>) -> &C {
        let _ = Self::WITNESS_MASK_LIMIT;

        self.comps.get_unchecked(id.idx()).assume_init_ref()
    }

    #[inline]
    pub unsafe fn get_mut(&mut self, id: Id<C>) -> &mut C {
        let _ = Self::WITNESS_MASK_LIMIT;

        // self.comps.get_unchecked_mut(id.idx()).assume_init_mut()
        self.comps[id.idx()].assume_init_mut()
    }

    #[inline]
    pub fn iter_indices(&self) -> impl Iterator<Item = usize> + use<C> {
        let _ = Self::WITNESS_MASK_LIMIT;
        let bitmap = self.bitmap;
        (0..C::MAX).filter_map(move |i| {
            if bitmap & (1 << i) != 0 {
                Some(i)
            } else {
                None
            }
        })
    }

    #[inline]
    pub fn clear(&mut self) {
        self.iter_indices().for_each(|idx| {
            self.remove(idx);
        });
        assert_eq!(self.bitmap, 0);
    }

    #[inline]
    pub fn has(&self) -> Has<C> {
        Has(PhantomData)
    }
}

pub trait Storable: Sized {
    /// The maximum number of components of this type that may be present.
    const MAX: usize;
    type Gen: Default + Copy + PartialEq;
}

pub trait Component<E>: Storable<Gen = ()> + Sized {
    fn get_id(entity: &E) -> Option<Id<Self>>;
    fn get_id_mut(entity: &mut E) -> &mut Option<Id<Self>>;
}

pub struct Entities<E: Storable>
where
    [(); E::MAX]:,
{
    // TODO: Don't use `Store`, use something that tracks generation too
    // TODO: Also, store a bit array for each component that allows us to very quickly skip entities that don't have certain components via a LSB LUT
    pub(crate) entities: Store<E>,
    pub(crate) gens: [E::Gen; E::MAX],
    pub(crate) to_delete: Mask,
}

impl<E: Storable> Default for Entities<E>
where
    [(); E::MAX]:,
{
    fn default() -> Self {
        Self {
            entities: Default::default(),
            gens: [E::Gen::default(); E::MAX],
            to_delete: 0,
        }
    }
}

impl<E: Storable<Gen = u8> + Default> Entities<E>
where
    [(); E::MAX]:,
{
    #[inline]
    pub fn create(&mut self) -> EntityBuilder<E> {
        let idx = self.entities.insert(E::default());
        self.gens[idx] += 1;
        assert!(self.gens[idx] != 0, "entity generations exhausted!");
        let id = Id::new(idx, self.gens[idx]);
        EntityBuilder { entities: self, id }
    }

    pub fn len(&self) -> usize {
        self.entities.len()
    }
}

impl<E: Storable> Entities<E>
where
    [(); E::MAX]:,
{
    #[inline]
    pub fn join<'a, J: Joinable<E> + 'a>(&'a self, join: J) -> Join<'a, E, J> {
        Join(self, join)
    }

    #[track_caller]
    #[inline]
    pub fn delete(&mut self, id: Id<E>) {
        if self.gens[id.idx()] == id.generation() {
            self.to_delete |= 1 << id.idx();
        } else {
            panic!("Tried to delete already-deleted entity");
        }
    }

    #[inline]
    fn iter(&self) -> impl Iterator<Item = (Id<E>, &E)> + '_ {
        self.entities.iter_indices().map(|idx| {
            let id = Id::new(idx, self.gens[idx]);
            // SAFETY: We've checked inhabitance
            // SAFETY: Must be in-bounds, we created it!
            let e = unsafe { self.entities.comps.get_unchecked(idx).assume_init_ref() };
            (id, e)
        })
    }
}

pub struct Join<'e, E: Storable, J>(&'e Entities<E>, J)
where
    [(); E::MAX]:;

impl<'e, E: Storable, J> Join<'e, E, J>
where
    [(); E::MAX]:,
    J: Joinable<E> + 'e,
{
    #[inline]
    pub fn get(&mut self, id: impl Into<Option<Id<E>>>) -> Option<J::Item<'e>> {
        let id = id.into()?;
        // Check that the entity still exists first!
        if id.generation() != self.0.gens[id.idx()] {
            return None;
        }
        // SAFETY: Component must exist if we created them
        unsafe { self.1.fetch(id, self.0.entities.get(id)) }
    }
}

impl<'e, E: Storable, J> IntoIterator for Join<'e, E, J>
where
    [(); E::MAX]:,
    J: Joinable<E> + 'e,
{
    type Item = J::Item<'e>;
    type IntoIter = impl Iterator<Item = J::Item<'e>> + 'e;

    #[inline]
    fn into_iter(mut self) -> Self::IntoIter {
        self.0
            .iter()
            // SAFETY: We never revisit this entity
            .filter_map(move |(id, e)| unsafe { self.1.fetch(id, e) })
    }
}

#[must_use]
pub struct EntityBuilder<'a, E: Storable>
where
    [(); E::MAX]:,
{
    entities: &'a mut Entities<E>,
    id: Id<E>,
}

impl<'a, E: Storable> EntityBuilder<'a, E>
where
    [(); E::MAX]:,
{
    #[inline]
    pub fn with<C>(self, store: &mut Store<C>, comp: C) -> Self
    where
        [(); C::MAX]:,
        C: Component<E>,
    {
        // ID is valid
        let entity = unsafe { self.entities.entities.get_mut(self.id) };
        if let Some(comp_id) = C::get_id(entity) {
            // We just fetched the comp ID, it must be valid
            unsafe {
                *store.get_mut(comp_id) = comp;
            }
        } else {
            let comp_id = store.insert(comp);
            // Safety: ID originates from within ECS
            unsafe {
                *C::get_id_mut(entity) = Some(Id::new(comp_id, ()));
            }
        }
        self
    }

    #[inline]
    pub fn finish(self) -> Id<E> {
        self.id
    }
}

pub trait Joinable<E: Storable> {
    type Item<'e>
    where
        E: 'e;
    unsafe fn fetch<'e>(&mut self, entity_id: Id<E>, entity: &'e E) -> Option<Self::Item<'e>>;

    fn maybe(self) -> Maybe<Self>
    where
        Self: Sized,
    {
        Maybe(self)
    }
}

pub struct Maybe<J>(J);

impl<'a, E: Storable, J: Joinable<E>> Joinable<E> for Maybe<J> {
    type Item<'e>
        = Option<J::Item<'e>>
    where
        E: 'e;
    #[inline]
    unsafe fn fetch<'e>(&mut self, entity_id: Id<E>, entity: &'e E) -> Option<Self::Item<'e>> {
        Some(self.0.fetch(entity_id, entity))
    }
}

impl<'a, E: Storable> Joinable<E> for &'a Entities<E>
where
    [(); E::MAX]:,
{
    type Item<'e>
        = Id<E>
    where
        E: 'e;
    #[inline]
    unsafe fn fetch<'e>(&mut self, entity_id: Id<E>, _entity: &'e E) -> Option<Self::Item<'e>> {
        Some(entity_id)
    }
}

impl<'a, E: Storable, C: Component<E>> Joinable<E> for &'a mut Store<C>
where
    [(); C::MAX]:,
{
    type Item<'e>
        = &'a mut C
    where
        E: 'e;
    #[inline]
    unsafe fn fetch<'e>(&mut self, _entity_id: Id<E>, entity: &'e E) -> Option<Self::Item<'e>> {
        let r = self.get_mut(C::get_id(entity)?);
        // SAFETY: Lifetime extension is permitted because we never revisit this component
        Some(&mut *(r as *mut _))
    }
}

impl<'a, E: Storable, C: Component<E>> Joinable<E> for &'a Store<C>
where
    [(); C::MAX]:,
{
    type Item<'e>
        = &'a C
    where
        E: 'e;
    #[inline]
    unsafe fn fetch<'e>(&mut self, _entity_id: Id<E>, entity: &'e E) -> Option<Self::Item<'e>> {
        Some(self.get(C::get_id(entity)?))
    }
}

pub struct Ids<C>(PhantomData<C>);

impl<C> Ids<C> {
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

impl<C: Component<E>, E: Storable> Joinable<E> for Ids<C> {
    type Item<'e>
        = Id<C>
    where
        E: 'e;
    #[inline]
    unsafe fn fetch<'e>(&mut self, _entity_id: Id<E>, entity: &'e E) -> Option<Self::Item<'e>> {
        C::get_id(entity)
    }
}

pub struct Has<C>(PhantomData<C>);

impl<C: Component<E>, E: Storable> Joinable<E> for Has<C> {
    type Item<'e>
        = HasEntry<'e, C, E>
    where
        E: 'e;
    #[inline]
    unsafe fn fetch<'e>(&mut self, _entity_id: Id<E>, entity: &'e E) -> Option<Self::Item<'e>> {
        Some(HasEntry(C::get_id(entity)?, PhantomData))
    }
}
pub struct HasEntry<'e, C: Storable, E>(Id<C>, PhantomData<&'e E>);

impl<'e, C: Storable, E> HasEntry<'e, C, E> {
    #[inline]
    pub fn get<'c>(&self, store: &'c Store<C>) -> &'c C
    where
        [(); C::MAX]:,
    {
        // SAFETY: we hold a reference to the entity, and we check that the component is present on creation
        unsafe { store.get(self.0) }
    }
    #[inline]
    pub fn get_mut<'c>(&self, store: &'c mut Store<C>) -> &'c mut C
    where
        [(); C::MAX]:,
    {
        // SAFETY: we hold a reference to the entity, and we check that the component is present on creation
        unsafe { store.get_mut(self.0) }
    }
}

macro_rules! impl_join_for_tuple {
    () => {};
    ($head:ident $($X:ident)*) => {
        impl_join_for_tuple!($($X)*);
        impl_join_for_tuple!(~ $head $($X)*);
    };
    (~ $($X:ident)*) => {
        #[allow(non_snake_case)]
        impl<$($X: Joinable<E>),*, E: Storable> Joinable<E> for ($($X,)*) {
            type Item<'e> = ($($X::Item<'e>,)*) where E: 'e;
            #[inline]
            unsafe fn fetch<'e>(&mut self, entity_id: Id<E>, entity: &'e E) -> Option<Self::Item<'e>> {
                let ($($X,)*) = self;
                let ($($X,)*) = ($($X.fetch(entity_id, entity)?,)*);
                Some(($($X,)*))
            }
        }
    };
}

impl_join_for_tuple!(A_ B_ C_ D_ E_ F_ G_ H_ I_ J_ K_ L_ M_ N_ O_ P_ Q_ R_ S_ T_ U_ V_ W_ X_ Y_ Z_);

#[macro_export]
macro_rules! make_ecs {
    ($(#[$meta:meta])* $vis:vis struct $entity_name:ident[$entity_max:expr] {
        $($comp:ident: $comp_ty:ty [$comp_max:expr]),* $(,)?
    }) => {
        $(#[$meta])* $vis struct $entity_name {
            $($comp: Option<$crate::ecs::Id<$comp_ty>>,)*
        }

        impl $crate::ecs::Storable for $entity_name {
            const MAX: usize = $entity_max;
            type Gen = u8;
        }

        impl $crate::ecs::Entities<$entity_name> {
            #[inline]
            pub fn clear(&mut self, $($comp: &mut $crate::ecs::Store<$comp_ty>),*) {
                self.entities.clear();
                $($comp.clear();)*
            }

            #[inline]
            pub fn maintain(&mut self, $($comp: &mut $crate::ecs::Store<$comp_ty>),*) {
                let mut idx = 0;
                while self.to_delete != 0 {
                    if self.to_delete & 1 != 0 {
                        let entity = self.entities.remove(idx).unwrap();
                        $(
                            if let Some(comp_id) = <$comp_ty as $crate::ecs::Component<$entity_name>>::get_id(&entity) {
                                $comp.remove(comp_id.idx());
                            }
                        )*
                    }
                    self.to_delete >>= 1;
                    idx += 1;
                }
            }
        }

        $(
            impl $crate::ecs::Storable for $comp_ty {
                const MAX: usize = $comp_max;
                type Gen = ();
            }
            impl $crate::ecs::Component<$entity_name> for $comp_ty {
                #[inline]
                fn get_id(entity: &$entity_name) -> Option<$crate::ecs::Id<Self>> { entity.$comp }
                #[inline]
                fn get_id_mut(entity: &mut $entity_name) -> &mut Option<$crate::ecs::Id<Self>> { &mut entity.$comp }
            }
        )*
    };
}
