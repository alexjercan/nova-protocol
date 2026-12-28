//! End to end over the REAL generated content: the campaign membership
//! contract. It lives here rather than in `nova_assets` because half its input
//! is the authoring toolchain's own generators, not a synthetic fixture.
//!
//! The base game ships four campaigns: the three tutorial stories, then season
//! one, the mainline story. A mod may declare its own over the same scenarios.
//! Both shapes are checked here: every shipped list must resolve, and a
//! mod-declared list must merge over base without a conflict.

use nova_assets::{draft::prelude::AssetDraft, merge_draft_bundles};
use nova_authoring::generation;
use nova_scenario::prelude::CampaignConfig;

/// The mainline campaign and the chapter it opens on.
const CAMPAIGN: &str = "season_one";
const CHAPTER_ONE: &str = "base/season_one_chapter_one";

/// The scenario a MOD's campaign is declared over: base content that the
/// mainline campaign does not name.
const MEMBER: &str = "base/tutorial";

/// Base's own content, merged the way the game merges it.
fn base_content() -> Vec<AssetDraft> {
    let mut base: Vec<AssetDraft> = generation::build_scenarios()
        .into_iter()
        .map(AssetDraft::Scenario)
        .collect();
    base.extend(
        generation::build_campaign_content()
            .into_iter()
            .map(AssetDraft::from),
    );
    base
}

/// The shipped campaigns resolve: each is registered under its own id, its
/// members are real scenarios, and each one is a launchable chapter.
#[test]
fn the_shipped_campaigns_resolve_their_chapters() {
    let base = base_content();
    let outcome = merge_draft_bundles([base.iter()]);
    assert!(
        outcome.conflicts.is_empty(),
        "base content merges clean: {:?}",
        outcome.conflicts
    );

    let campaign = outcome
        .campaigns
        .get(CAMPAIGN)
        .expect("the base campaign registers");
    assert_eq!(
        campaign.scenarios,
        vec![CHAPTER_ONE],
        "the season lists its chapters in play order"
    );

    assert_eq!(outcome.campaigns.len(), 4, "three stories and one season");
    for member in outcome
        .campaigns
        .values()
        .flat_map(|campaign| &campaign.scenarios)
    {
        let scenario = outcome
            .scenarios
            .get(member)
            .unwrap_or_else(|| panic!("campaign member '{member}' resolves to a real scenario"));
        // A backdrop is scenery that poses its own camera and hands the player
        // no ship, and a practice range belongs to the lesson that names it.
        // Either is a lint Error in a campaign, and the picker would render no
        // row for one.
        assert!(
            scenario.picker_lists(),
            "'{member}' is a launchable chapter, not a backdrop or a practice range"
        );
    }
}

/// Merge the base content and a mod-style campaign over it, then resolve the
/// mod campaign's membership. It must list its chapters in declared play order,
/// and every member must resolve to a merged scenario. This is the "real
/// mapping, not display-name parsing" contract: the order comes from the
/// campaign's own list, not from anything a title happens to say.
#[test]
fn a_merged_mod_campaign_resolves_members_in_play_order() {
    let base = base_content();
    let story = [AssetDraft::Campaign(CampaignConfig {
        id: "campaign_under_test".to_string(),
        name: "Campaign Under Test".to_string(),
        scenarios: vec![MEMBER.to_string()],
    })];

    let outcome = merge_draft_bundles([base.iter(), story.iter()]);
    assert!(
        outcome.conflicts.is_empty(),
        "base and campaign content merge clean: {:?}",
        outcome.conflicts
    );

    let campaign = outcome
        .campaigns
        .get("campaign_under_test")
        .expect("the campaign registers");
    assert_eq!(
        campaign.scenarios,
        vec![MEMBER],
        "members resolve in the campaign's declared play order"
    );
    assert!(
        outcome.scenarios.contains_key(MEMBER),
        "campaign member '{MEMBER}' resolves to a real scenario"
    );
    assert!(
        outcome.campaigns.contains_key(CAMPAIGN),
        "a mod's campaign joins the base campaign rather than replacing it"
    );
}

/// The campaigns ship as ONE generated file, beside the scenarios they name.
#[test]
fn the_campaigns_ship_as_one_generated_file() {
    let campaigns: Vec<_> = generation::content_files()
        .into_iter()
        .filter(|(rel, _)| rel.contains("/campaigns/"))
        .map(|(rel, _)| rel)
        .collect();
    assert_eq!(campaigns, vec!["base/campaigns/base.content.ron"]);
    assert!(
        generation::build_scenarios()
            .iter()
            .any(|scenario| scenario.id == CHAPTER_ONE),
        "the season's first chapter is base content"
    );
}
