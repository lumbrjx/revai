//! The skill and its example must stay in step with the viewer.

const SKILL: &str = include_str!("../agent/skills/revai/SKILL.md");
const EXAMPLE: &str = include_str!("../agent/skills/revai/example.json");
const README: &str = include_str!("../README.md");

#[test]
fn example_notes_parse() {
    let n = revai::notes::parse(EXAMPLE).expect("example.json must be valid notes");
    assert!(n.blocks.len() >= 2);
    assert!(
        n.blocks
            .iter()
            .any(|b| b.reason.is_some() && b.what.is_some() && !b.see.is_empty())
    );
    assert!(!n.words.is_empty());
}

#[test]
fn skill_has_required_parts() {
    assert!(SKILL.starts_with("---\nname: revai\n"), "frontmatter");
    for want in [
        ".revai/notes/",
        ".git/info/exclude",
        "revai <id>",
        "example.json",
    ] {
        assert!(SKILL.contains(want), "SKILL.md must mention {want}");
    }
}

#[test]
fn skill_lists_every_notes_field() {
    for field in [
        "\"id\"",
        "\"created\"",
        "\"title\"",
        "\"source\"",
        "\"why\"",
        "\"blocks\"",
        "\"words\"",
        "\"anchor\"",
        "\"reason\"",
        "\"what\"",
        "\"see\"",
        "\"story\"",
        "\"lines\"",
        "\"links\"",
        "\"from\"",
        "\"to\"",
    ] {
        assert!(SKILL.contains(field), "SKILL.md must explain {field}");
    }
}

#[test]
fn skill_opens_the_viewer_in_tmux_with_a_fallback() {
    for want in [
        "TMUX",
        "tmux new-window",
        "revai <id> --play",
        "git rev-parse --show-toplevel",
    ] {
        assert!(SKILL.contains(want), "SKILL.md must mention {want}");
    }
}

#[test]
fn example_story_parses() {
    let n = revai::notes::parse(EXAMPLE).unwrap();
    assert!(n.story.len() >= 2);
    assert!(n.story.iter().all(|s| !s.why.is_empty()));
}

#[test]
fn no_dash_characters() {
    for (name, text) in [
        ("SKILL.md", SKILL),
        ("example.json", EXAMPLE),
        ("README.md", README),
    ] {
        assert!(
            !text.contains('\u{2014}') && !text.contains('\u{2013}'),
            "{name} has an em or en dash"
        );
    }
}

#[test]
fn skill_reads_new_files_and_staged_changes() {
    for want in [
        "git ls-files --others --exclude-standard",
        "git diff --cached",
    ] {
        assert!(
            SKILL.contains(want),
            "SKILL.md must tell the agent to run `{want}`"
        );
    }
}

#[test]
fn skill_finds_the_exclude_file_the_git_way() {
    assert!(SKILL.contains("git rev-parse --git-path info/exclude"));
}

#[test]
fn example_links_match_the_story() {
    let n = revai::notes::parse(EXAMPLE).unwrap();
    let links = n.links.as_deref().unwrap_or_default();
    assert!(!links.is_empty(), "the example shows how to write links");
    let steps = n.story.len() as u32;
    for l in links {
        assert!((1..=steps).contains(&l.from) && (1..=steps).contains(&l.to), "{l:?}");
        assert_ne!(l.from, l.to);
        assert!(!l.why.is_empty());
    }
}

#[test]
fn skill_tells_the_agent_how_to_write_links() {
    for want in [
        "count from 1",
        "affects",
        "no link for steps that only follow each other",
    ] {
        assert!(SKILL.contains(want), "SKILL.md must say: {want}");
    }
}

#[test]
fn skill_has_a_show_mode_for_code_that_did_not_change() {
    for want in [
        "/revai nvim show",
        "/revai cli show",
        ":RevaiStory start <id>",
        "\"blocks\": []",
        "tmux list-clients",
    ] {
        assert!(SKILL.contains(want), "SKILL.md must mention {want}");
    }
}

#[test]
fn readme_documents_the_story_map() {
    for want in ["story map", "`m`", "\"links\"", "animate = false"] {
        assert!(README.contains(want), "README.md must mention {want}");
    }
}

#[test]
fn skill_opens_where_the_owner_says() {
    for want in [
        "argument-hint: \"[nvim|cli] [review|show]",
        "`/revai cli`",
        "`/revai nvim`",
        "Never open a tmux window",
        "Never open it in NeoVim",
        "no word",
    ] {
        assert!(SKILL.contains(want), "SKILL.md must say: {want}");
    }
}
