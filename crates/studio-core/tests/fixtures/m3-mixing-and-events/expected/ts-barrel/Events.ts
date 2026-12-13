export default {
  "combat_follow_up": {
    "actions": [
      {
        "type": "play",
        "target": "alarm_beacon",
        "probability": 0.5,
        "tags": [
          "combat"
        ]
      },
      {
        "type": "pause",
        "target": "theme_loop"
      },
      {
        "type": "resume",
        "target": "theme_loop",
        "delay": 400.0
      }
    ]
  },
  "combat_start": {
    "actions": [
      {
        "type": "load_bank",
        "target": "combat_sfx"
      },
      {
        "type": "set_mixer_state",
        "snapshotName": "combat_mix"
      },
      {
        "type": "play",
        "target": "dialogue_callout",
        "delay": 120.0,
        "tags": [
          "combat",
          "callout"
        ]
      },
      {
        "type": "play",
        "target": "footstep_3d",
        "delay": 250.0,
        "probability": 0.75,
        "tags": [
          "combat"
        ]
      },
      {
        "type": "trigger_event",
        "target": "combat_follow_up",
        "delay": 500.0
      }
    ]
  },
  "pause_and_cleanup": {
    "actions": [
      {
        "type": "cancel_pending",
        "targetTags": [
          "callout"
        ]
      },
      {
        "type": "add_mixer_modifier",
        "snapshotName": "paused_overlay",
        "modifierId": "pause_layer",
        "priority": 200.0
      },
      {
        "type": "stop",
        "target": "dialogue_callout",
        "options": {
          "allowTail": true,
          "fadeOut": 150.0
        }
      },
      {
        "type": "remove_mixer_modifier",
        "modifierId": "pause_layer",
        "delay": 300.0
      },
      {
        "type": "unload_bank",
        "target": "combat_sfx",
        "delay": 600.0
      }
    ]
  }
} as const;
