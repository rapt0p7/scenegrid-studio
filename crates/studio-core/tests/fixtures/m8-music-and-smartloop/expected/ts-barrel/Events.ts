export default {
  "enter_combat_music": {
    "actions": [
      {
        "type": "music_transition",
        "target": "music_theme",
        "targetRegion": "combat",
        "transitionRegionName": "bridge",
        "options": {
          "quantize": "NextBar",
          "quantizeInterval": 1.0,
          "crossfadeDuration": 250.0,
          "tailDuration": 100.0,
          "interruptable": true,
          "offsetMode": "None"
        }
      },
      {
        "type": "play_stinger",
        "target": "stinger_hit",
        "quantize": "Immediate",
        "referenceTrackId": "music_theme"
      }
    ]
  },
  "start_music": {
    "actions": [
      {
        "type": "start_loop",
        "target": "music_theme",
        "startRegion": "explore"
      }
    ]
  },
  "stop_music": {
    "actions": [
      {
        "type": "stop_loop",
        "target": "music_theme"
      }
    ]
  }
} as const;
