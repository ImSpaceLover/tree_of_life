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

#[test]
fn extra_graft_and_species_survive_a_round_trip() {
    mods::install(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../examples/mods")
            .as_path(),
    )
    .unwrap();
    use h3core::world::{
        kind_named,
        survival::web::{Knot, Modifier, Numbers, Times},
        Kind,
    };
    let id = "grove:thorn";
    let spell = Spell::of_graft(id).unwrap();
    assert_ne!(spell, Spell::Bolt);
    assert_eq!(Knot::of_graft(id).unwrap().graft(), Some(id));
    let times = Times {
        power: 1.,
        duration: 1.,
        range: 1.,
        mana: 1.,
        recharge: 1.,
    };
    let n = Numbers::for_spell(times, &[Modifier::Pursuit], spell);
    assert!(n.pursuit);
    assert_eq!((n.speed, n.reach, n.size), (1.6, 1.875, 0.65));
    assert_eq!(spell.about().mana, 7.);
    assert_eq!(kind_named("grove:briar_spider"), Some(10501));
    assert_eq!(Kind::of(10501).unwrap().name, "grove:briar_spider");
    let mut w = World::new(WorldParams::default());
    w.start_survival();
    for (name, n) in [("fibre", 1), ("piece_wood", 2)] {
        let k = w.item_kinds().by_id(name).unwrap();
        w.give(k, n);
    }
    assert!(w.craft(id));
    let answer = h3core::console::run(&mut w, "spawn grove:briar_spider");
    assert!(answer.contains("10501"), "{answer}");
    w.update(0.05, &Default::default());
    assert!(w.creatures().any(|c| c.kind == 10501), "before save");
    let twig = w.item_kinds().by_id("twig_wand").unwrap();
    w.give(twig, 1);
    let at = (0..35)
        .find(|i| w.pocket(*i).is_some_and(|p| p.0 == "twig_wand"))
        .unwrap();
    if at != 29 {
        w.shift_pocket(at as u16, 29, 1);
    }
    w.survival.as_mut().unwrap().selected = Some(0);
    w.update(0.05, &Default::default());
    let own = w.held().unwrap().own;
    let wand = w.survival.as_mut().unwrap().wands.get_mut(&own).unwrap();
    wand.web =
        h3core::world::survival::web::Web::of_sockets(false, [Some(spell), None, None, None]).0;
    let bytes = w.save();
    w.load(&bytes).unwrap();
    w.update(0.05, &Default::default());
    assert_eq!(w.have(id), 1);
    let wand = &w.survival.as_ref().unwrap().wands[&own];
    assert_eq!(wand.web.cells[2].unwrap().knot, Knot::Spell(spell));
    let before = wand.mana;
    w.player.pitch = 1.2;
    w.update(
        0.05,
        &h3core::world::FrameInput {
            dig: true,
            ..Default::default()
        },
    );
    assert!(w.flying_spells().any(|(_, silk, _)| !silk));
    let spent = before - w.survival.as_ref().unwrap().wands[&own].mana;
    assert!((6.5..=7.1).contains(&spent), "mana spent {spent}");
    assert!(w.creatures().any(|c| c.kind == 10501));
}
