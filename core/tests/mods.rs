use h3core::{
    params::WorldParams,
    world::{
        mods,
        survival::{goods, wand::Spell},
        World,
    },
};
#[test]
fn craft_and_reload_mod_item() {
    mods::install(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../examples/mods")
            .as_path(),
    )
    .unwrap();
    assert_eq!(Spell::Bolt.about().mana, 9.);
    assert_eq!(goods::good("grove:tonic").unwrap().feeds, (18., 8.));
    let mut world = World::new(WorldParams::default());
    world.start_survival();
    for (name, n) in [("leaf", 2), ("sap", 1)] {
        let k = world.item_kinds().by_id(name).unwrap();
        world.give(k, n);
    }
    assert!(world.craft("grove:tonic"));
    let data = world.save();
    world.load(&data).unwrap();
    assert_eq!(world.have("grove:tonic"), 1);
    h3core::console::run(&mut world, "damage 35");
    world.update(0.05, &Default::default());
    let health = world.body_health().unwrap();
    assert!(health < 90.0);
    assert!(world.eat_good("grove:tonic"));
    assert!(world.body_health().unwrap() > health);
    assert_eq!(world.have("grove:tonic"), 0);
}
