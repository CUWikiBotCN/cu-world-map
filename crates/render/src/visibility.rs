//! CPU-side visibility bitsets uploaded to the map shader.
//!
//! Type 0 and object 0 are reserved for terrain, liquids and the backdrop and
//! are always visible. Object visibility is stored separately so hiding an
//! object also hides its lines, tilemaps and lights.

use std::collections::HashMap;

use cu_world_map_core::{InactiveObjects, ObserverMode, ViewSettings};

use crate::scene::{ObjectMeta, TypeMeta};

pub(crate) fn bit_set(words: &[u32], id: u32) -> bool {
    words
        .get((id >> 5) as usize)
        .is_some_and(|word| word & (1 << (id & 31)) != 0)
}

pub fn type_bits(settings: &ViewSettings, types: &[TypeMeta]) -> Vec<u32> {
    let mut words = vec![0u32; types.len().div_ceil(32).max(1)];
    words[0] = 1;
    for (index, meta) in types.iter().enumerate().skip(1) {
        if settings.group_visible(&meta.group) && settings.type_visible(&meta.key) {
            words[index >> 5] |= 1 << (index & 31);
        }
    }
    words
}

pub fn object_bits(
    settings: &ViewSettings,
    objects: &[ObjectMeta],
    observer_default_hidden: bool,
    client_export: bool,
) -> Vec<u32> {
    let max_id = objects.iter().map(|object| object.id).max().unwrap_or(0);
    let mut hidden = vec![false; max_id as usize + 1];
    let hide_inactive = settings.inactive_objects == InactiveObjects::AsExported;
    let hide_other = !settings.other_players;
    let hide_observer = match settings.observer {
        ObserverMode::Hide => true,
        ObserverMode::Show => false,
        ObserverMode::Auto => observer_default_hidden,
    };
    let hide_source = |object: &ObjectMeta| {
        client_export
            && object.source_relevant
            && match settings.object_source {
                cu_world_map_core::ObjectSource::All => false,
                cu_world_map_core::ObjectSource::HostSynced => !object.host_synced,
                cu_world_map_core::ObjectSource::Local => object.host_synced,
            }
    };

    for object in objects {
        if (hide_inactive && object.inactive_by)
            || (hide_other && object.other_player)
            || (hide_observer && object.observer)
            || hide_source(object)
        {
            hidden[object.id as usize] = true;
        }
    }

    let parents: HashMap<u32, Option<u32>> = objects
        .iter()
        .map(|object| (object.id, object.parent))
        .collect();
    for object in objects {
        let mut parent = object.parent;
        while let Some(id) = parent {
            if hidden.get(id as usize).copied().unwrap_or(false) {
                hidden[object.id as usize] = true;
                break;
            }
            parent = parents.get(&id).copied().flatten();
        }
    }

    let mut words = vec![0u32; hidden.len().div_ceil(32).max(1)];
    words[0] = 1;
    for object in objects {
        if !hidden[object.id as usize] {
            words[object.id as usize >> 5] |= 1 << (object.id & 31);
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults() -> ViewSettings {
        ViewSettings::default()
    }

    fn types() -> Vec<TypeMeta> {
        vec![
            TypeMeta {
                key: "__always__".to_owned(),
                name: "__always__".to_owned(),
                group: String::new(),
            },
            TypeMeta {
                key: "containers/crate".to_owned(),
                name: "crate".to_owned(),
                group: "containers".to_owned(),
            },
            TypeMeta {
                key: "containers/medcrate".to_owned(),
                name: "medcrate".to_owned(),
                group: "containers".to_owned(),
            },
            TypeMeta {
                key: "players/player".to_owned(),
                name: "player".to_owned(),
                group: "players".to_owned(),
            },
        ]
    }

    #[test]
    fn type_zero_is_always_visible() {
        let mut settings = defaults();
        settings.terrain = false;
        let bits = type_bits(&settings, &types());
        assert_eq!(bits[0] & 1, 1);
    }

    #[test]
    fn group_and_type_toggles_hide_bits() {
        let mut settings = defaults();
        settings.groups.insert("containers".to_owned(), false);
        let bits = type_bits(&settings, &types());
        assert_eq!(bits[0] & (1 << 1), 0);
        assert_eq!(bits[0] & (1 << 2), 0);
        assert_eq!(bits[0] & (1 << 3), 1 << 3);

        let mut settings = defaults();
        settings
            .types
            .insert("containers/medcrate".to_owned(), false);
        let bits = type_bits(&settings, &types());
        assert_eq!(bits[0] & (1 << 1), 1 << 1);
        assert_eq!(bits[0] & (1 << 2), 0);
    }

    fn objects() -> Vec<ObjectMeta> {
        vec![
            ObjectMeta {
                id: 1,
                parent: None,
                inactive_by: true,
                other_player: false,
                observer: false,
                ..Default::default()
            },
            ObjectMeta {
                id: 2,
                parent: Some(1),
                inactive_by: false,
                other_player: false,
                observer: false,
                ..Default::default()
            },
            ObjectMeta {
                id: 3,
                parent: None,
                inactive_by: false,
                other_player: true,
                observer: false,
                ..Default::default()
            },
            ObjectMeta {
                id: 4,
                parent: None,
                inactive_by: false,
                other_player: false,
                observer: true,
                ..Default::default()
            },
            ObjectMeta {
                id: 5,
                world: true,
                net_synced: true,
                source_relevant: true,
                host_synced: true,
                ..Default::default()
            },
            ObjectMeta {
                id: 6,
                world: true,
                net_synced: false,
                source_relevant: true,
                host_synced: false,
                ..Default::default()
            },
            ObjectMeta {
                id: 7,
                world: false,
                net_synced: true,
                ..Default::default()
            },
        ]
    }

    #[test]
    fn mod_sleep_can_hide_a_subtree() {
        let mut settings = defaults();
        settings.inactive_objects = InactiveObjects::AsExported;
        let bits = object_bits(&settings, &objects(), false, false);
        assert_eq!(bits[0] & (1 << 1), 0);
        assert_eq!(bits[0] & (1 << 2), 0);
        assert_eq!(bits[0] & (1 << 3), 1 << 3);
    }

    #[test]
    fn other_players_hide_the_subtree() {
        let mut settings = defaults();
        settings.other_players = false;
        let bits = object_bits(&settings, &objects(), false, false);
        assert_eq!(bits[0] & (1 << 3), 0);
    }

    #[test]
    fn observer_modes() {
        let bits = object_bits(&defaults(), &objects(), true, false);
        assert_eq!(bits[0] & (1 << 4), 0);
        let bits = object_bits(&defaults(), &objects(), false, false);
        assert_eq!(bits[0] & (1 << 4), 1 << 4);
        let mut settings = defaults();
        settings.observer = ObserverMode::Show;
        let bits = object_bits(&settings, &objects(), true, false);
        assert_eq!(bits[0] & (1 << 4), 1 << 4);
        settings.observer = ObserverMode::Hide;
        let bits = object_bits(&settings, &objects(), false, false);
        assert_eq!(bits[0] & (1 << 4), 0);
    }

    #[test]
    fn object_source_filters_only_world_objects() {
        let mut settings = defaults();
        settings.object_source = cu_world_map_core::ObjectSource::HostSynced;
        let bits = object_bits(&settings, &objects(), false, true);
        assert_eq!(bits[0] & (1 << 5), 1 << 5);
        assert_eq!(bits[0] & (1 << 6), 0);
        assert_eq!(bits[0] & (1 << 7), 1 << 7);

        settings.object_source = cu_world_map_core::ObjectSource::Local;
        let bits = object_bits(&settings, &objects(), false, true);
        assert_eq!(bits[0] & (1 << 5), 0);
        assert_eq!(bits[0] & (1 << 6), 1 << 6);
        assert_eq!(bits[0] & (1 << 7), 1 << 7);
    }

    #[test]
    fn object_source_is_ignored_outside_client_exports() {
        let mut settings = defaults();
        settings.object_source = cu_world_map_core::ObjectSource::HostSynced;
        let bits = object_bits(&settings, &objects(), false, false);
        assert_eq!(bits[0] & (1 << 5), 1 << 5);
        assert_eq!(bits[0] & (1 << 6), 1 << 6);
        assert_eq!(bits[0] & (1 << 7), 1 << 7);
    }
}
