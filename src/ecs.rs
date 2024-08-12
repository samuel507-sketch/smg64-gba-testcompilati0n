use super::*;

use core::{
    marker::PhantomData,
    mem::{size_of, MaybeUninit},
    num::NonZeroU8,
};

// TODO: Make `Mask` an associated type of `Component` to allow for different mask sizes for each component
type Mask = u32;

#[repr(transparent)]
pub struct Id<T>(NonZeroU8, PhantomData<T>);

impl<T> Copy for Id<T> {}
impl<T> Clone for Id<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> PartialEq for Id<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<T> Id<T> {
    fn new(idx: usize) -> Self {
        debug_assert!(idx <= 254);
        // SAFETY: Checked in debug mode
        unsafe { Self(NonZeroU8::new_unchecked(idx as u8 + 1), PhantomData) }
    }

    fn idx(&self) -> usize {
        self.0.get() as usize - 1
    }
}

pub struct Store<C, const N: usize> {
    bitmap: Mask,
    comps: [MaybeUninit<C>; N],
}

impl<C, const N: usize> Default for Store<C, N> {
    fn default() -> Self {
        Self {
            bitmap: 0,
            comps: MaybeUninit::uninit_array(),
        }
    }
}

impl<C, const N: usize> Store<C, N> {
    #[allow(dead_code)]
    const WITNESS_MASK_LIMIT: () = assert!(N <= size_of::<Mask>() * 8);

    #[inline]
    fn insert(&mut self, comp: C) -> Id<C> {
        let _ = Self::WITNESS_MASK_LIMIT;

        let free_idx = self.bitmap.trailing_ones() as usize;
        if free_idx < N {
            self.comps[free_idx].write(comp);
            self.bitmap |= 1 << free_idx;
            Id::new(free_idx)
        } else {
            panic!(
                "No space to insert a new `{}` component",
                core::any::type_name::<C>()
            );
        }
    }

    #[inline]
    fn remove(&mut self, id: Id<C>) -> Option<C> {
        let _ = Self::WITNESS_MASK_LIMIT;

        let mask = 1 << id.idx() as u32;
        if self.bitmap & mask != 0 {
            self.bitmap &= !mask;
            // SAFETY: We've just checked inhabitance
            unsafe { Some(self.comps[id.idx()].assume_init_read()) }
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

        self.comps.get_unchecked_mut(id.idx()).assume_init_mut()
    }

    pub fn iter_ids(&self) -> impl Iterator<Item = Id<C>> {
        let _ = Self::WITNESS_MASK_LIMIT;
        let bitmap = self.bitmap;
        (0..N).filter_map(move |i| {
            if bitmap & (1 << i) != 0 {
                Some(Id::new(i))
            } else {
                None
            }
        })
    }

    pub fn clear(&mut self) {
        self.iter_ids().for_each(|id| {
            self.remove(id);
        });
    }
}

pub trait Component<E>: Sized {
    fn get_id(entity: &E) -> Option<Id<Self>>;
    fn get_id_mut(entity: &mut E) -> &mut Option<Id<Self>>;
}

pub struct Entities<E, const N: usize> {
    // TODO: Don't use `Store`, use something that tracks generation too
    entities: Store<E, N>,
}

impl<E, const N: usize> Default for Entities<E, N> {
    fn default() -> Self {
        Self {
            entities: Default::default(),
        }
    }
}

impl<E: Default, const N: usize> Entities<E, N> {
    #[inline]
    pub fn create(&mut self) -> EntityBuilder<E, N> {
        let id = self.entities.insert(E::default());
        EntityBuilder { entities: self, id }
    }

    pub fn clear(&mut self) {
        self.entities.clear();
    }
}

impl<E, const N: usize> Entities<E, N> {
    pub fn comp<'a, C, const M: usize>(
        &self,
        store: &'a Store<C, M>,
        id: impl Into<Option<Id<E>>>,
    ) -> Option<&'a C>
    where
        C: Component<E>,
    {
        // SAFETY: Component must exist if we created it
        unsafe { Some(store.get(C::get_id(self.entities.get(id.into()?))?)) }
    }

    pub fn comp_mut<'a, C, const M: usize>(
        &self,
        store: &'a mut Store<C, M>,
        id: impl Into<Option<Id<E>>>,
    ) -> Option<&'a mut C>
    where
        C: Component<E>,
    {
        // SAFETY: Component must exist if we created it
        unsafe { Some(store.get_mut(C::get_id(self.entities.get(id.into()?))?)) }
    }

    pub fn join<'a, J: Joinable<E> + 'a>(&'a self, mut join: J) -> Join<'a, E, J, N> {
        Join(self, join)
    }

    pub fn iter(&self) -> impl Iterator<Item = &E> + '_ {
        self.entities.iter_ids().map(|id| {
            // SAFETY: We've checked inhabitance
            unsafe { self.entities.comps[id.idx()].assume_init_ref() }
        })
    }
}

pub struct Join<'a, E, J, const N: usize>(&'a Entities<E, N>, J);

impl<'a, E, J, const N: usize> Join<'a, E, J, N>
where
    J: Joinable<E> + 'a,
{
    pub fn get(&mut self, id: impl Into<Option<Id<E>>>) -> Option<J::Item> {
        // SAFETY: Component must exist if we created them
        unsafe { self.1.fetch(self.0.entities.get(id.into()?)) }
    }
}

impl<'a, E, J, const N: usize> IntoIterator for Join<'a, E, J, N>
where
    J: Joinable<E> + 'a,
{
    type Item = J::Item;
    type IntoIter = impl Iterator<Item = J::Item> + 'a;

    fn into_iter(mut self) -> Self::IntoIter {
        self.0
            .iter()
            // SAFETY: We never revisit this entity
            .filter_map(move |e| unsafe { self.1.fetch(e) })
    }
}

#[must_use]
pub struct EntityBuilder<'a, E, const N: usize> {
    entities: &'a mut Entities<E, N>,
    id: Id<E>,
}

impl<'a, E, const N: usize> EntityBuilder<'a, E, N> {
    #[inline]
    pub fn with<C, const M: usize>(mut self, store: &mut Store<C, M>, comp: C) -> Self
    where
        C: Component<E>,
    {
        let comp_id = store.insert(comp);
        // Safety: ID originates from within ECS
        unsafe {
            *C::get_id_mut(self.entities.entities.get_mut(self.id)) = Some(comp_id);
        }
        self
    }

    #[inline]
    pub fn finish(self) -> Id<E> {
        self.id
    }
}

pub trait Joinable<E> {
    type Item;
    unsafe fn fetch(&mut self, entity: &E) -> Option<Self::Item>;
}

impl<'a, E, C: Component<E>, const N: usize> Joinable<E> for &'a mut Store<C, N> {
    type Item = &'a mut C;
    unsafe fn fetch(&mut self, entity: &E) -> Option<Self::Item> {
        let r = self.get_mut(C::get_id(entity)?);
        // SAFETY: Lifetime extension is permitted because we never revisit this component
        Some(&mut *(r as *mut _))
    }
}

impl<'a, E, C: Component<E>, const N: usize> Joinable<E> for &'a Store<C, N> {
    type Item = &'a C;
    unsafe fn fetch(&mut self, entity: &E) -> Option<Self::Item> {
        Some(self.get(C::get_id(entity)?))
    }
}

pub struct Ids<C>(PhantomData<C>);

impl<C> Ids<C> {
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

impl<C: Component<E>, E> Joinable<E> for Ids<C> {
    type Item = Id<C>;
    unsafe fn fetch(&mut self, entity: &E) -> Option<Self::Item> {
        C::get_id(entity)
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
        impl<$($X: Joinable<E>),*, E> Joinable<E> for ($($X,)*) {
            type Item = ($($X::Item,)*);
            unsafe fn fetch(&mut self, entity: &E) -> Option<Self::Item> {
                let ($($X,)*) = self;
                let ($($X,)*) = ($($X.fetch(entity)?,)*);
                Some(($($X,)*))
            }
        }
    };
}

impl_join_for_tuple!(A_ B_ C_ D_ /*E_ F_ G_ H_ I_ J_ K_ L_ M_ N_ O_ P_ Q_ R_ S_ T_ U_ V_ W_ X_ Y_ Z_*/);

#[macro_export]
macro_rules! make_entity {
    ($(#[$meta:meta])* $vis:vis struct $entity_name:ident {
        $($comp:ident: $comp_ty:ty),* $(,)?
    }) => {
        $(#[$meta])* $vis struct $entity_name {
            $($comp: Option<$crate::ecs::Id<$comp_ty>>,)*
        }

        $(
            impl $crate::ecs::Component<$entity_name> for $comp_ty {
                fn get_id(entity: &$entity_name) -> Option<$crate::ecs::Id<Self>> { entity.$comp }
                fn get_id_mut(entity: &mut $entity_name) -> &mut Option<$crate::ecs::Id<Self>> { &mut entity.$comp }
            }
        )*
    };
}
