export default {
  "alarm_beacon": {
    "busId": "sfx",
    "isLoop": true,
    "spatial": {
      "distanceModel": "inverse",
      "panningModel": "HRTF",
      "refDistance": 2.0,
      "maxDistance": 60.0,
      "rolloffFactor": 1.5
    }
  },
  "dialogue_callout": {
    "busId": "voice",
    "ducking": {
      "target": "music",
      "intensity": 0.75
    },
    "tail": "radio_tail"
  },
  "footstep_3d": {
    "busId": "sfx",
    "spatial": true
  },
  "radio_tail": {
    "busId": "voice"
  },
  "theme_loop": {
    "busId": "music",
    "isLoop": true
  },
  "ui_pan_cue": {
    "busId": "sfx",
    "hasPanner": true
  }
} as const;
