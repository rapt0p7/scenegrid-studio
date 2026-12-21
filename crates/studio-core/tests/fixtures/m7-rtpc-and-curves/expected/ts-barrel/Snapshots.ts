export default {
  "combat": {
    "buses": {
      "sfx": {
        "gain": 1.0,
        "rtpc": {
          "filterFrequency": {
            "gameParam": "intensity",
            "curve": [
              {
                "x": 0.0,
                "y": -1800.0
              },
              {
                "x": 0.5,
                "y": -600.0
              },
              {
                "x": 1.0,
                "y": 0.0
              }
            ],
            "smoothing": 75.0
          }
        }
      }
    }
  }
} as const;
