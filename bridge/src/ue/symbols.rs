//! The engine's functions and variables the bridge uses, found by their (mangled) names in the game's executable.

use std::sync::OnceLock;

use crate::mac::macho;

/// Declares the symbols: a field each, with the name it is found by.
macro_rules! symbols {
    ($($(#[$doc:meta])* $field:ident = $name:literal,)*) => {
        /// Where each of the engine's functions and variables is in this process.
        #[derive(Debug, Clone, Copy)]
        pub struct Symbols { $($(#[$doc])* pub $field: usize,)* }

        /// The names looked up.
        const NAMES: &[&str] = &[$($name),*];

        /// Looks every symbol up; the names of those missing, if any.
        fn find() -> Result<Symbols, String> {
            let found = macho::lookup(NAMES);
            let missing: Vec<&str> = NAMES.iter().copied().filter(|n| !found.contains_key(n)).collect();
            match missing.is_empty() {
                true => Ok(Symbols { $($field: found.get($name).copied().unwrap_or_default(),)* }),
                false => Err(format!("not in this build of the game: {}", missing.join(", "))),
            }
        }
    };
}

symbols! {
    /// `UPalGameEngine`'s virtual table
    engine_table = "_ZTV14UPalGameEngine",
    /// `UGameEngine::Tick(float, bool)`
    engine_tick = "_ZN11UGameEngine4TickEfb",
    /// `GUObjectArray`: every object there is
    objects = "GUObjectArray",
    /// the pool of names
    names = "_ZL12NamePoolData",
    /// `GWorld`: the world being played
    world = "GWorld",
    /// `FName::FName(const char16_t*, EFindName)`
    name_from = "_ZN5FNameC1EPKDs9EFindName",
    /// `FMemory::Malloc(size_t, uint32)`
    malloc = "_ZN7FMemory6MallocEmj",
    /// `FMemory::Free(void*)`
    free = "_ZN7FMemory4FreeEPv",
    /// `UClass::StaticClass()`: the class of classes
    class_class = "_ZN6UClass11StaticClassEv",
    /// `StaticFindFirstObject(UClass*, const char16_t*, EFindFirstObjectOptions, ELogVerbosity::Type, const char16_t*)`
    find_first = "_Z21StaticFindFirstObjectP6UClassPKDs23EFindFirstObjectOptionsN13ELogVerbosity4TypeES2_",
    /// `GetObjectsOfClass(const UClass*, TArray<UObject*>&, bool, EObjectFlags, EInternalObjectFlags)`
    objects_of_class = "_Z17GetObjectsOfClassPK6UClassR6TArrayIP7UObject22TSizedDefaultAllocatorILi32EEEb12EObjectFlags20EInternalObjectFlags",
    /// `UClass::FindFunctionByName(FName, EIncludeSuperFlag::Type) const`
    find_function = "_ZNK6UClass18FindFunctionByNameE5FNameN17EIncludeSuperFlag4TypeE",
    /// `UStruct::InitializeStruct(void*, int) const`
    init_struct = "_ZNK7UStruct16InitializeStructEPvi",
    /// `UStruct::DestroyStruct(void*, int) const`
    destroy_struct = "_ZNK7UStruct13DestroyStructEPvi",
    /// `UObject::ProcessEvent(UFunction*, void*)`
    process_event = "_ZN7UObject12ProcessEventEP9UFunctionPv",
    /// `AActor::ProcessEvent(UFunction*, void*)`
    actor_process_event = "_ZN6AActor12ProcessEventEP9UFunctionPv",
    /// `FText::ToString() const`
    text_string = "_ZNK5FText8ToStringEv",
    /// `FText::FromString(const FString&)`
    text_from = "_ZN5FText10FromStringERK7FString",
    /// `UCommonGameViewportClient::InputKey(const FInputKeyEventArgs&)`
    input_key = "_ZN25UCommonGameViewportClient8InputKeyERK18FInputKeyEventArgs",
}

/// The symbols, once found.
static SYMBOLS: OnceLock<Symbols> = OnceLock::new();

/// Looks the symbols up (reading a million names takes a moment: once, as the library is loaded).
pub fn load() -> Result<(), String> {
    let found = find()?;
    let _ = SYMBOLS.set(found);
    Ok(())
}

/// The symbols (None before [`load`], or in a build of the game that lacks one).
pub fn get() -> Option<&'static Symbols> {
    SYMBOLS.get()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_is_not_the_game_lacks_them() {
        assert!(find().unwrap_err().contains("GUObjectArray"));
        assert!(get().is_none());
    }
}
