//! What each feature keeps, by the type of it: a feature has its own state
//! without a field for it in the window. It is made the first time it is
//! asked for.

use std::{
    any::{Any, TypeId, type_name},
    cell::OnceCell,
};

/// One of each type that was asked for.
#[derive(Default)]
pub(crate) struct States {
    first: OnceCell<Box<Link>>,
}

/// One of them, and the way to those that came after it. There are about as
/// many as there are features, so going through them is nothing.
struct Link {
    of: TypeId,
    called: &'static str,
    state: Box<dyn Any>,
    next: OnceCell<Box<Link>>,
}

impl Link {
    fn new<T: Default + 'static>() -> Self {
        Self {
            of: TypeId::of::<T>(),
            called: type_name::<T>(),
            state: Box::<T>::default(),
            next: OnceCell::new(),
        }
    }
}

impl States {
    /// The one of this type, to look at.
    pub(crate) fn get<T: Default + 'static>(&self) -> &T {
        let mut link = self.first.get_or_init(|| Box::new(Link::new::<T>()));
        loop {
            if let Some(state) = link.state.downcast_ref() {
                return state;
            }
            link = link.next.get_or_init(|| Box::new(Link::new::<T>()));
        }
    }

    /// The one of this type, to change.
    pub(crate) fn get_mut<T: Default + 'static>(&mut self) -> &mut T {
        // There is one after this.
        self.get::<T>();
        let mut link = self.first.get_mut();
        while let Some(this) = link {
            if this.of == TypeId::of::<T>() {
                return this.state.downcast_mut().expect("it is of that type");
            }
            link = this.next.get_mut();
        }
        unreachable!("it was just made")
    }
}

impl std::fmt::Debug for States {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut all = f.debug_list();
        let mut link = self.first.get();
        while let Some(this) = link {
            all.entry(&this.called);
            link = this.next.get();
        }
        all.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Default, PartialEq)]
    struct One(u8);
    #[derive(Debug, Default, PartialEq)]
    struct Other(String);

    #[test]
    fn each_type_has_one_that_is_made_when_it_is_asked_for_and_stays() {
        let mut states = States::default();
        assert_eq!(states.get::<One>(), &One(0));
        states.get_mut::<One>().0 = 7;
        states.get_mut::<Other>().0.push('a');
        assert_eq!(states.get::<One>(), &One(7));
        assert_eq!(states.get::<Other>(), &Other("a".to_owned()));
        states.get_mut::<One>().0 += 1;
        assert_eq!(states.get::<One>(), &One(8));
        let told = format!("{states:?}");
        assert_eq!(told.matches("One").count(), 1, "{told}");
        assert_eq!(told.matches("Other").count(), 1, "{told}");
    }
}
