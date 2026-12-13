export default {
  "master": {
    "gain": 1.0
  },
  "music": {
    "gain": 0.8,
    "sends": {
      "master": 1.0
    },
    "sidechain": {
      "enabled": true
    }
  },
  "reverb_aux": {
    "gain": 0.7,
    "filter": {
      "type": "reverb",
      "reverbTime": 2.4,
      "reverbDecay": 1.8
    },
    "sends": {
      "master": 1.0
    }
  },
  "sfx": {
    "gain": 0.9,
    "filter": {
      "type": "lowpass",
      "frequency": 3600.0,
      "Q": 0.85
    },
    "sends": {
      "master": 1.0,
      "reverb_aux": 0.35
    }
  },
  "voice": {
    "gain": 0.95,
    "sends": {
      "master": 1.0,
      "reverb_aux": 0.2
    }
  }
} as const;
