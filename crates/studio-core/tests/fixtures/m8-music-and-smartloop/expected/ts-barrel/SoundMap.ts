export default {
  "ambient_grains": {
    "isScatterer": true,
    "sources": [
      "grain_spark"
    ],
    "spawnRate": [
      400.0,
      900.0
    ],
    "scatterDistance": [
      2.0,
      12.0
    ],
    "maxPolyphony": 4,
    "sync": {
      "quantize": "NextBeat",
      "referenceTrackId": "music_theme"
    }
  },
  "grain_spark": {
    "busId": "sfx"
  },
  "music_theme": {
    "busId": "music",
    "smartLoop": {
      "regions": {
        "bridge": [
          4410,
          6615,
          0.0,
          0.0
        ],
        "combat": [
          6615,
          11025,
          50.0,
          150.0
        ],
        "explore": [
          0,
          4410,
          0.0,
          120.0
        ]
      },
      "bpm": 120.0,
      "beatsPerBar": 4.0,
      "crossfade": 250.0,
      "magnets": [
        {
          "region": "explore",
          "targetRegion": "combat",
          "condition": {
            "param": "tension",
            "operator": ">=",
            "value": 0.75,
            "hysteresis": 0.05
          },
          "quantize": {
            "type": "NextGridDivision",
            "division": "1/4"
          },
          "transitionRegionName": "bridge",
          "crossfadeDuration": 180.0,
          "tailDuration": 120.0,
          "offsetMode": "Relative"
        }
      ]
    }
  },
  "stinger_hit": {
    "busId": "sfx"
  }
} as const;
