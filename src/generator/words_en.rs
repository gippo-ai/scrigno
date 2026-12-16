//! Word list for memorable passwords (our own list; the original ships a larger one).

pub const WORDS: &[&str] = &[
    "able", "acorn", "actor", "adapt", "adobe", "agent", "agile", "alarm", "album", "alley", "alpha", "amber", "ample",
    "anchor", "angle", "ankle", "apple", "apron", "arena", "argue", "armor", "arrow", "aspen", "atlas", "attic",
    "audio", "autumn", "avenue", "award", "axis", "bacon", "badge", "bagel", "baker", "bamboo", "banjo", "barrel",
    "basil", "basin", "beach", "beacon", "beard", "beaver", "berry", "bicycle", "bingo", "birch", "bison", "blade",
    "blanket", "blaze", "blend", "bloom", "blossom", "board", "bonus", "border", "bottle", "boulder", "bounce",
    "bracket", "branch", "brave", "bread", "breeze", "brick", "bridge", "brief", "bright", "brook", "brush", "bubble",
    "bucket", "buffalo", "bundle", "burrow", "butter", "button", "cabin", "cable", "cactus", "camel", "camera",
    "candle", "canoe", "canvas", "canyon", "carbon", "cargo", "carpet", "carrot", "castle", "cedar", "cellar",
    "cement", "chalk", "charm", "cheese", "cherry", "chess", "chimney", "cider", "cinema", "circle", "citrus",
    "clever", "cliff", "climb", "clock", "cloud", "clover", "coast", "cobalt", "cocoa", "comet", "compass", "copper",
    "coral", "cotton", "cougar", "craft", "crane", "crater", "crayon", "creek", "cricket", "crisp", "crown", "crystal",
    "cube", "cupcake", "curtain", "cycle", "dagger", "daisy", "dancer", "dawn", "delta", "denim", "desert", "diamond",
    "dinner", "dock", "dolphin", "domain", "donkey", "dragon", "drawer", "dream", "drift", "drum", "dune", "eagle",
    "earth", "easel", "echo", "eclipse", "elbow", "ember", "emerald", "engine", "envoy", "epoch", "equal", "escape",
    "falcon", "fable", "fabric", "feather", "fence", "fern", "ferry", "fiber", "fiddle", "field", "finch", "fjord",
    "flame", "flask", "fleet", "flint", "flora", "flute", "focus", "forest", "fossil", "fountain", "fox", "frame",
    "frost", "fudge", "galaxy", "garden", "garlic", "gazelle", "gecko", "gentle", "geyser", "ginger", "glacier",
    "glider", "globe", "glove", "goblet", "golden", "gondola", "gopher", "gourd", "granite", "grape", "gravel",
    "grove", "guitar", "gully", "habit", "hammer", "harbor", "harvest", "hazel", "heron", "hickory", "hollow", "honey",
    "horizon", "hornet", "husky", "igloo", "imprint", "index", "indigo", "inlet", "island", "ivory", "jacket",
    "jaguar", "jasmine", "jelly", "jester", "jewel", "jigsaw", "jolly", "journey", "juniper", "kayak", "kernel",
    "kettle", "kitten", "kiwi", "koala", "ladder", "lagoon", "lantern", "laser", "lattice", "lava", "lemon", "lentil",
    "lever", "library", "lilac", "linen", "lizard", "lobster", "locket", "lotus", "lumber", "lunar", "lynx", "magnet",
    "mango", "maple", "marble", "marsh", "meadow", "medal", "melon", "meteor", "mint", "mirror", "mitten", "monsoon",
    "mosaic", "moss", "motor", "muffin", "mural", "mustang", "nectar", "needle", "nest", "nickel", "noble", "nomad",
    "noodle", "north", "nugget", "nutmeg", "oasis", "ocean", "octave", "olive", "onion", "opal", "orbit", "orchard",
    "orchid", "otter", "outlet", "oval", "oyster", "paddle", "palace", "panda", "panther", "paper", "parade", "parcel",
    "parrot", "pasta", "pastel", "peach", "pebble", "pelican", "pencil", "pepper", "piano", "pickle", "pigeon",
    "pillow", "pilot", "pine", "pixel", "planet", "plaza", "plum", "polar", "pond", "poppy", "portal", "potato",
    "prairie", "prism", "pumpkin", "puzzle", "quail", "quartz", "quest", "quill", "quiver", "rabbit", "radar",
    "radish", "rain", "ranch", "raven", "reef", "relic", "ribbon", "ridge", "river", "robin", "rocket", "rodeo",
    "rover", "ruby", "saddle", "saffron", "salmon", "sandal", "satin", "savanna", "scarf", "scout", "season", "shadow",
    "shell", "shelter", "shore", "signal", "silk", "silver", "sketch", "sled", "slope", "smoke", "snail", "socket",
    "solar", "sonnet", "spark", "sparrow", "sphere", "spice", "spider", "spiral", "sponge", "spruce", "squash",
    "stable", "stamp", "starling", "steam", "stone", "storm", "straw", "stream", "sugar", "summit", "sunset", "swamp",
    "swan", "sweater", "syrup", "tablet", "tango", "teapot", "temple", "thistle", "thunder", "tiger", "timber",
    "toast", "token", "topaz", "torch", "tower", "trail", "travel", "tulip", "tundra", "tunnel", "turtle", "tuxedo",
    "twig", "umbrella", "unicorn", "valley", "vapor", "velvet", "violet", "violin", "voyage", "wafer", "walnut",
    "walrus", "wander", "water", "willow", "window", "winter", "wizard", "wombat", "yacht", "yarn", "yeti", "yogurt",
    "zebra", "zenith", "zephyr", "zigzag", "zinc", "zipper", "zodiac", "acrobat", "admiral", "airship", "almond",
    "antenna", "anvil", "apricot", "aquarium", "arcade", "armada", "asteroid", "aurora", "avocado", "badger",
    "balcony", "ballet", "banner", "barley", "bazaar", "beetle", "biscuit", "blizzard", "blueprint", "bobcat",
    "bonfire", "bouquet", "bramble", "breaker", "bronze", "buckle", "bugle", "cabbage", "caramel", "cardinal",
    "carousel", "cashew", "catalog", "cavern", "celery", "chamber", "chapel", "cheetah", "chestnut", "chorus",
    "cinnamon", "clarinet", "coconut", "condor", "cookie", "cosmos", "cottage", "coyote", "crescent", "cushion",
    "cypress", "dandelion", "daybreak", "dewdrop", "diesel", "dimple", "dinosaur", "domino", "doorway", "dragonfly",
    "driftwood", "dumpling", "dynamo", "eggplant", "elephant", "elevator", "falconry", "fiesta", "firefly", "flamingo",
    "folklore", "freckle", "gadget",
];

#[cfg(test)]
mod tests {
    #[test]
    fn unique() {
        let mut v: Vec<&str> = super::WORDS.to_vec();
        v.sort();
        let n = v.len();
        v.dedup();
        assert_eq!(n, v.len());
    }
}
