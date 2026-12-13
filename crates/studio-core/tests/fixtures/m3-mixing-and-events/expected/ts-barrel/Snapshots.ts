export default {
  "combat_mix": {
    "buses": {
      "master": {
        "gain": 1.0
      },
      "reverb_aux": {
        "gain": 0.8,
        "filter": {
          "type": "reverb",
          "reverbTime": 1.4,
          "reverbDecay": 2.2
        }
      },
      "sfx": {
        "gain": 1.0,
        "filter": null,
        "sends": {
          "reverb_aux": 0.5
        }
      },
      "voice": {
        "gain": 1.0,
        "sends": {
          "reverb_aux": null
        }
      }
    }
  },
  "paused_overlay": {
    "buses": {
      "music": {
        "gain": 0.35,
        "filter": {
          "type": "lowpass",
          "frequency": 900.0,
          "Q": 1.2
        }
      },
      "sfx": {
        "gain": 0.25
      },
      "voice": {
        "gain": 0.8
      }
    }
  }
} as const;
