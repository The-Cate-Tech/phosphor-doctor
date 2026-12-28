// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Dennis Walter Godowsky
//! Sound: the card, the programs that carry it, and the mute button.

use super::{Answer, Ctx, Skip};
use crate::{Finding, Job, Level};

pub fn run(ctx: &Ctx) -> Answer {
    let h = ctx.h;
    let Some(cards) = h.read("/proc/asound/cards") else { return Err(Skip::Absent("This PC has no sound".into())) };
    if cards.contains("no soundcards") {
        return Err(Skip::Absent("No sound card is in use".into()));
    }
    let shown: Vec<String> = cards.lines().filter(|l| l.contains("]:")).map(|l| l.trim().to_string()).collect();
    if h.uid() == 0 {
        return Err(Skip::Unknown("Sound belongs to the person at the desktop, not to root. Run Doctor as yourself.".into()));
    }
    let run_dir = h.var("XDG_RUNTIME_DIR").unwrap_or_default();
    let state = |u: &str| h.run(&["systemctl", "--user", "is-active", u]).map(|o| o.out.trim().to_string()).unwrap_or_default();
    let pipewire = state("pipewire.service");
    if pipewire.is_empty() || (h.var("DISPLAY").is_none() && h.var("WAYLAND_DISPLAY").is_none() && pipewire != "active") {
        return Err(Skip::Absent("No desktop is running here, so nothing plays sound".into()));
    }
    let fresh = |f: Finding| {
        f.fix(
            "Restart sound",
            "Stops and starts the programs that carry sound. Music or a call that's going on is cut off for a moment.",
            Job::RestartSound,
        )
    };
    let director = state("wireplumber.service");
    if pipewire != "active" || director != "active" || (!run_dir.is_empty() && !h.exists(&format!("{run_dir}/pipewire-0"))) {
        return Ok(vec![fresh(
            Finding::new(
                "sound-stopped",
                Level::Problem,
                "The sound system isn't running",
                "Two programs carry sound from your apps to the speakers, and at least one of them has stopped.",
            )
            .saw(format!("pipewire: {pipewire}"))
            .saw(format!("wireplumber: {}", if director.is_empty() { "unknown" } else { &director }))
            .saw_all(shown),
        )]);
    }
    let status = h.run(&["wpctl", "status"]).map_err(|e| Skip::Unknown(format!("wpctl {e}")))?;
    let outs = sinks(&status.out);
    if outs.iter().all(|s| s.contains("Dummy Output")) {
        return Ok(vec![fresh(
            Finding::new("no-speaker", Level::Problem, "The PC has nowhere to send sound", "There is a sound card, but the sound system found no speaker, headphones or screen on it to play through. Restarting sound often brings it back. If not, look in Settings, Sound, and check that the right device is chosen.")
                .saw_all(shown)
                .saw("outputs: none"),
        )]);
    }
    let v = h.text(&["wpctl", "get-volume", "@DEFAULT_AUDIO_SINK@"]).unwrap_or_default();
    let now = outs.iter().find(|s| s.contains('*')).or(outs.first()).cloned().unwrap_or_default();
    let base = |id, title, what| Finding::new(id, Level::Note, title, what).saw(now.clone()).saw(v.trim());
    if v.contains("[MUTED]") {
        return Ok(vec![base(
            "sound-muted",
            "Sound is muted",
            "Everything works, but the speaker in use is switched to silent. If you did that yourself, all is well.",
        )
        .fix("Unmute", "Switches the speaker in use back on at the volume it had.", Job::Unmute)]);
    }
    if v.trim() == "Volume: 0.00" {
        return Ok(vec![base("sound-at-zero", "The volume is at zero", "Everything works, but the volume is all the way down.")
            .hand("Turn it up to 40%:", "wpctl set-volume @DEFAULT_AUDIO_SINK@ 40%")]);
    }
    Ok(vec![])
}

/// The lines under "Sinks:" in the Audio part.
fn sinks(status: &str) -> Vec<String> {
    let audio = status.split("\nAudio").nth(1).unwrap_or("").split("\nVideo").next().unwrap_or("");
    let line = |l: &str| l.trim_matches(|c: char| c.is_whitespace() || "│├└─".contains(c)).to_string();
    audio.lines().skip_while(|l| !l.contains("Sinks:")).skip(1).map(line).take_while(|l| !l.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;
    use crate::host::Fake;

    const OK: &str = "PipeWire 'pipewire-0' [1.4.9]\n └─ Clients:\n\nAudio\n ├─ Devices:\n │      46. Family 17h HD Audio Controller      [alsa]\n │  \n ├─ Sinks:\n │  *   52. Family 17h Analog Stereo            [vol: 0.40]\n │      53. HDMI                                 [vol: 1.00]\n │  \n ├─ Sources:\n │  *   54. Mic\n\nVideo\n ├─ Sinks:\n";

    fn desk(vol: &str, status: &str) -> Fake {
        pc().file("/proc/asound/cards", " 0 [Generic        ]: HDA-Intel - HD-Audio Generic\n                      HD-Audio Generic at 0xfc\n")
            .env("WAYLAND_DISPLAY", "wayland-0")
            .cmd("systemctl --user is-active pipewire.service", 0, "active\n")
            .cmd("systemctl --user is-active wireplumber.service", 0, "active\n")
            .cmd("wpctl status", 0, status)
            .cmd("wpctl get-volume @DEFAULT_AUDIO_SINK@", 0, vol)
    }

    #[test]
    fn sound() {
        assert_eq!(sinks(OK).len(), 2);
        assert!(go(run, &desk("Volume: 0.40\n", OK)).is_empty());
        assert_eq!(go(run, &desk("Volume: 0.40 [MUTED]\n", OK))[0].fixes[0].job, Job::Unmute);
        assert_eq!(go(run, &desk("Volume: 0.00\n", OK))[0].id, "sound-at-zero");
        assert_eq!(go(run, &desk("", "x\nAudio\n ├─ Sinks:\n │  *   33. Dummy Output   [vol: 1.00]\n │  \n"))[0].id, "no-speaker");
        assert_eq!(go(run, &desk("", OK).cmd("systemctl --user is-active wireplumber.service", 3, "failed\n"))[0].id, "sound-stopped");
    }

    #[test]
    fn a_server_is_not_ill() {
        assert!(matches!(run(&Ctx::new(&pc(), &Default::default())), Err(Skip::Absent(_))));
    }
}
