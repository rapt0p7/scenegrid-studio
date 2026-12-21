export default {
  "master": {
    "gain": 1.0
  },
  "reverb_bus": {
    "gain": 1.0,
    "filter": {
      "type": "reverb",
      "reverbTime": 2.2,
      "reverbDecay": 1.6
    },
    "sends": {
      "master": 1.0
    }
  },
  "sfx": {
    "gain": 1.0,
    "filter": {
      "type": "lowpass",
      "frequency": 4200.0,
      "Q": 0.8
    },
    "sends": {
      "master": 1.0,
      "reverb_bus": 0.25
    },
    "rtpc": {
      "gain": {
        "gameParam": "intensity",
        "curve": {
          "type": "s-curve",
          "minX": 0.0,
          "maxX": 1.0,
          "minY": 0.4,
          "maxY": 1.0
        },
        "smoothing": 60.0
      },
      "sendLevel": {
        "gameParam": "intensity",
        "curve": {
          "type": "linear",
          "minX": 0.0,
          "maxX": 1.0,
          "minY": 0.2,
          "maxY": 1.0
        },
        "sendTargetBus": "reverb_bus",
        "smoothing": 40.0
      }
    }
  }
} as const;
