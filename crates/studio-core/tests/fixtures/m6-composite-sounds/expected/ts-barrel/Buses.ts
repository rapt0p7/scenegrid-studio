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
  "sfx": {
    "gain": 0.9,
    "sends": {
      "master": 1.0
    }
  }
} as const;
