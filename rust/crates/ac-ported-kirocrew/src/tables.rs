//! The Rust port of `tables.py`.
//!
//! Channel-neutral Markdown table rendering for outbound messages.


use std::collections::HashMap;

const TABLE_POLICY_OFF: &str = "off";
const TABLE_POLICY_CARDS: &str = "cards";
const TABLE_POLICY_GRID: &str = "grid";
const TABLE_POLICY_NATIVE: &str = "native";
const TABLE_POLICY_AUTO: &str = "auto";

const GRID_MAX_DISPLAY_COLUMNS: usize = 42;
const GRID_SEP: &str = " | ";
const GRID_SEP_WIDTH: usize = 3;
const MAX_INDENT: usize = 3;

const RAW_HTML_TAGS: [(&str, &str); 4] = [
    ("<script", "</script>"),
    ("<pre", "</pre>"),
    ("<style", "</style>"),
    ("<textarea", "</textarea>"),
];

const BLOCK_HTML_TAGS: &[&str] = &[
    "address",
    "article",
    "aside",
    "base",
    "basefont",
    "blockquote",
    "body",
    "caption",
    "center",
    "col",
    "colgroup",
    "dd",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "frame",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hgroup",
    "hr",
    "html",
    "iframe",
    "legend",
    "li",
    "link",
    "main",
    "menu",
    "menuitem",
    "nav",
    "noframes",
    "ol",
    "optgroup",
    "option",
    "p",
    "param",
    "search",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "title",
    "tr",
    "track",
    "ul",
];

// Packed Unicode 14.0.0 tables matching Python 3.11's `unicodedata`:
// each u32 entry encodes `(start_codepoint << 11) | (end_codepoint - start_codepoint)`.
const ZERO_WIDTH_RANGES: &[u32] = &[
    0x0018004e, 0x001a801f, 0x00241804, 0x002c882c, 0x002df800, 0x002e0801, 0x002e2001, 0x002e3800,
    0x0030800a, 0x00325814, 0x00338000, 0x0036b006, 0x0036f805, 0x00373801, 0x00375003, 0x00388800,
    0x0039801a, 0x003f5808, 0x003fe800, 0x0040b003, 0x0040d808, 0x00412802, 0x00414804, 0x0042c802,
    0x0044c007, 0x00465017, 0x0047181c, 0x0049e000, 0x004a6800, 0x004a8803, 0x004de000, 0x004e6800,
    0x004ff000, 0x0051e000, 0x00526800, 0x0055e000, 0x00566800, 0x0059e000, 0x005a6800, 0x005e6800,
    0x0061e000, 0x00626800, 0x0062a801, 0x0065e000, 0x00666800, 0x0069d801, 0x006a6800, 0x006e5000,
    0x0071c002, 0x00724003, 0x0075c002, 0x00764003, 0x0078c001, 0x0079a800, 0x0079b800, 0x0079c800,
    0x007b8801, 0x007ba000, 0x007bd003, 0x007c0000, 0x007c1002, 0x007c3001, 0x007e3000, 0x0081b800,
    0x0081c801, 0x00846800, 0x009ae802, 0x00b8a001, 0x00b9a000, 0x00be9000, 0x00bee800, 0x00c54800,
    0x00c9c802, 0x00d0b801, 0x00d30000, 0x00d3a807, 0x00d3f800, 0x00d5800d, 0x00d5f80f, 0x00d9a000,
    0x00da2000, 0x00db5808, 0x00dd5001, 0x00df3000, 0x00df9001, 0x00e1b800, 0x00e68002, 0x00e6a00c,
    0x00e71006, 0x00e76800, 0x00e7a000, 0x00e7c001, 0x00ee003f, 0x01005802, 0x01030000, 0x0106800c,
    0x01070800, 0x0107280b, 0x01677802, 0x016bf800, 0x016f001f, 0x01815005, 0x0184c801, 0x05337800,
    0x0533a009, 0x0534f001, 0x05378001, 0x05403000, 0x05416000, 0x05462000, 0x05470011, 0x05495802,
    0x054a9800, 0x054d9800, 0x054e0000, 0x05558000, 0x05559002, 0x0555b801, 0x0555f001, 0x05560800,
    0x0557b000, 0x055f6800, 0x07d8f000, 0x07f1000f, 0x07f7f800, 0x080fe800, 0x08170000, 0x081bb004,
    0x08506800, 0x08507800, 0x0851c002, 0x0851f800, 0x08572801, 0x08692003, 0x08755801, 0x087a300a,
    0x087c1003, 0x08823000, 0x08838000, 0x0883f800, 0x0885c801, 0x08880002, 0x08899801, 0x088b9800,
    0x088e0000, 0x088e5000, 0x0891a801, 0x08974801, 0x0899d801, 0x089a6800, 0x089b3006, 0x089b8004,
    0x08a21000, 0x08a23000, 0x08a2f000, 0x08a61001, 0x08adf801, 0x08b1f800, 0x08b5b001, 0x08b95800,
    0x08c1c801, 0x08c9e801, 0x08ca1800, 0x08cf0000, 0x08d1a000, 0x08d23800, 0x08d4c800, 0x08e1f800,
    0x08ea1000, 0x08ea2001, 0x08ecb800, 0x0b578004, 0x0b598006, 0x0b7f8001, 0x0de4f000, 0x0e8b2804,
    0x0e8b6805, 0x0e8bd807, 0x0e8c2806, 0x0e8d5003, 0x0e921002, 0x0f000006, 0x0f004010, 0x0f00d806,
    0x0f011801, 0x0f013004, 0x0f098006, 0x0f157000, 0x0f176003, 0x0f468006, 0x0f4a2006,
];

const WIDE_LARGE_RANGES: &[(u32, u32)] = &[
    (0x003250, 0x004dbf),
    (0x004e00, 0x00a4cf),
    (0x00abfa, 0x00d7af),
    (0x012544, 0x012f8f),
    (0x013439, 0x0143ff),
    (0x014647, 0x0167ff),
    (0x016ff2, 0x01bbff),
    (0x01bca4, 0x01ceff),
    (0x01fbfa, 0x0e0000),
    (0x0e01f0, 0x0effff),
];

const WIDE_SMALL_RANGES: &[u32] = &[
    0x001bc001, 0x001c0003, 0x001c5800, 0x001c6800, 0x001d1000, 0x00298000, 0x002ab801, 0x002c5801,
    0x002c8000, 0x002e4007, 0x002f5803, 0x002fa80a, 0x00387000, 0x003a5801, 0x003d900d, 0x003fd801,
    0x00417001, 0x0041f800, 0x0042e001, 0x0042f800, 0x00435804, 0x00447800, 0x00449005, 0x004c2000,
    0x004c6801, 0x004c8801, 0x004d4800, 0x004d8800, 0x004d9802, 0x004dd001, 0x004e2801, 0x004e4801,
    0x004e7807, 0x004ec003, 0x004ef000, 0x004f2001, 0x004ff801, 0x00502000, 0x00505803, 0x00508801,
    0x00514800, 0x00518800, 0x0051a000, 0x0051b800, 0x0051d001, 0x0051e800, 0x00521803, 0x00524801,
    0x00527002, 0x00529006, 0x0052e800, 0x0052f806, 0x0053b809, 0x00542000, 0x00547000, 0x00549000,
    0x00554800, 0x00558800, 0x0055a000, 0x0055d001, 0x00563000, 0x00565000, 0x00567001, 0x0056880e,
    0x00572001, 0x00579006, 0x00580000, 0x00582000, 0x00586801, 0x00588801, 0x00594800, 0x00598800,
    0x0059a000, 0x0059d001, 0x005a2801, 0x005a4801, 0x005a7006, 0x005ac003, 0x005af000, 0x005b2001,
    0x005bc009, 0x005c2000, 0x005c5802, 0x005c8800, 0x005cb002, 0x005cd800, 0x005ce800, 0x005d0002,
    0x005d2802, 0x005d5802, 0x005dd003, 0x005e1802, 0x005e4800, 0x005e7001, 0x005e8805, 0x005ec00d,
    0x005fd804, 0x00606800, 0x00608800, 0x00614800, 0x0061d001, 0x00622800, 0x00624800, 0x00627006,
    0x0062b800, 0x0062d801, 0x0062f001, 0x00632001, 0x00638006, 0x00646800, 0x00648800, 0x00654800,
    0x0065a000, 0x0065d001, 0x00662800, 0x00664800, 0x00667006, 0x0066b805, 0x0066f800, 0x00672001,
    0x00678000, 0x0067980c, 0x00686800, 0x00688800, 0x006a2800, 0x006a4800, 0x006a8003, 0x006b2001,
    0x006c0000, 0x006c2000, 0x006cb802, 0x006d9000, 0x006de000, 0x006df001, 0x006e3802, 0x006e5803,
    0x006ea800, 0x006eb800, 0x006f0005, 0x006f8001, 0x006fa80b, 0x0071d803, 0x0072e024, 0x00741800,
    0x00742800, 0x00745800, 0x00752000, 0x00753000, 0x0075f001, 0x00762800, 0x00763800, 0x00767001,
    0x0076d001, 0x0077001f, 0x007a4000, 0x007b6803, 0x007cc000, 0x007de800, 0x007e6800, 0x007ed824,
    0x00863000, 0x00864004, 0x00867001, 0x0088005f, 0x00924800, 0x00927001, 0x0092b800, 0x0092c800,
    0x0092f001, 0x00944800, 0x00947001, 0x00958800, 0x0095b001, 0x0095f800, 0x00960800, 0x00963001,
    0x0096b800, 0x00988800, 0x0098b001, 0x009ad801, 0x009be802, 0x009cd005, 0x009fb001, 0x009ff001,
    0x00b4e802, 0x00b7c806, 0x00b8b008, 0x00b9b808, 0x00baa00b, 0x00bb6800, 0x00bb8800, 0x00bba00b,
    0x00bef001, 0x00bf5005, 0x00bfd005, 0x00c0d005, 0x00c3c806, 0x00c55804, 0x00c7b009, 0x00c8f800,
    0x00c96003, 0x00c9e003, 0x00ca0802, 0x00cb7001, 0x00cba80a, 0x00cd6003, 0x00ce5005, 0x00ced802,
    0x00d0e001, 0x00d2f800, 0x00d3e801, 0x00d45005, 0x00d4d005, 0x00d57001, 0x00d67830, 0x00da6802,
    0x00dbf800, 0x00dfa007, 0x00e1c002, 0x00e25002, 0x00e44806, 0x00e5d801, 0x00e64007, 0x00e7d804,
    0x00f8b001, 0x00f8f001, 0x00fa3001, 0x00fa7001, 0x00fac000, 0x00fad000, 0x00fae000, 0x00faf000,
    0x00fbf001, 0x00fda800, 0x00fe2800, 0x00fea001, 0x00fee000, 0x00ff8001, 0x00ffa800, 0x00fff800,
    0x01032800, 0x01039001, 0x01047800, 0x0104e802, 0x0106080e, 0x0107880e, 0x010c6003, 0x0118d001,
    0x01194801, 0x011f4803, 0x011f8000, 0x011f9800, 0x01213818, 0x01225814, 0x012fe801, 0x0130a001,
    0x0132400b, 0x0133f800, 0x01349800, 0x01350800, 0x01355001, 0x0135e801, 0x01362001, 0x01367000,
    0x0136a000, 0x01375000, 0x01379001, 0x0137a800, 0x0137d000, 0x0137e800, 0x01382800, 0x01385001,
    0x01394000, 0x013a6000, 0x013a7000, 0x013a9802, 0x013ab800, 0x013ca802, 0x013d8000, 0x013df800,
    0x0158d801, 0x015a8000, 0x015aa800, 0x015ba001, 0x015cb000, 0x0167a004, 0x01693000, 0x01694004,
    0x01697001, 0x016b4006, 0x016b880d, 0x016cb808, 0x016d3800, 0x016d7800, 0x016db800, 0x016df800,
    0x016e3800, 0x016e7800, 0x016eb800, 0x016ef800, 0x0172f1cb, 0x0181800e, 0x01820058, 0x0184d9ac,
    0x05316013, 0x0537c007, 0x053e5804, 0x053e9000, 0x053ea000, 0x053ed017, 0x05416802, 0x0541d005,
    0x0543c007, 0x05463007, 0x0546d005, 0x054aa00a, 0x054b001f, 0x054e7000, 0x054ed003, 0x054ff800,
    0x0551b808, 0x05527001, 0x0552d001, 0x05561817, 0x0557b809, 0x05583801, 0x05587801, 0x0558b808,
    0x05593800, 0x05597800, 0x055b6003, 0x055f7001, 0x06be3803, 0x06bfe003, 0x07c801ff, 0x07d8380b,
    0x07d8c004, 0x07d9b800, 0x07d9e800, 0x07d9f800, 0x07da1000, 0x07da2800, 0x07de180f, 0x07ec8001,
    0x07ee4006, 0x07ee801f, 0x07f0800f, 0x07f1803f, 0x07f3a800, 0x07f7e801, 0x07f80060, 0x07fdf802,
    0x07fe4001, 0x07fe8001, 0x07fec001, 0x07fee80a, 0x07ff7809, 0x07fff001, 0x08006000, 0x08013800,
    0x0801d800, 0x0801f000, 0x08027001, 0x0802f021, 0x0807d804, 0x08081803, 0x0809a002, 0x080c7800,
    0x080ce802, 0x080d082e, 0x080ff081, 0x0814e802, 0x0816880e, 0x0817e003, 0x08192008, 0x081a5804,
    0x081bd804, 0x081cf000, 0x081e2003, 0x081eb029, 0x0824f001, 0x08255005, 0x0826a003, 0x0827e003,
    0x08294007, 0x082b200a, 0x082bd800, 0x082c5800, 0x082c9800, 0x082cb000, 0x082d1000, 0x082d9000,
    0x082dd000, 0x082de842, 0x0839b808, 0x083ab009, 0x083b4017, 0x083c3000, 0x083d8800, 0x083dd844,
    0x08403001, 0x08404800, 0x0841b000, 0x0841c802, 0x0841e801, 0x0842b000, 0x0844f807, 0x0845802f,
    0x08479800, 0x0847b004, 0x0848e002, 0x0849d004, 0x084a003f, 0x084dc003, 0x084e8001, 0x08502000,
    0x08503804, 0x0850a000, 0x0850c000, 0x0851b001, 0x0851d803, 0x08524806, 0x0852c806, 0x0855001f,
    0x08573803, 0x0857b808, 0x0859b002, 0x085ab001, 0x085b9804, 0x085c9006, 0x085ce80b, 0x085d804f,
    0x08624836, 0x0865980c, 0x08679806, 0x08694007, 0x0869d125, 0x0873f800, 0x08755000, 0x08757001,
    0x0875904d, 0x08794007, 0x087ad015, 0x087c5025, 0x087e6013, 0x087fb808, 0x08827003, 0x0883b008,
    0x08861809, 0x08867001, 0x08874806, 0x0887d005, 0x0889a800, 0x088a4007, 0x088bb808, 0x088f0000,
    0x088fa80a, 0x08909000, 0x0891f840, 0x08943800, 0x08944800, 0x08947000, 0x0894f000, 0x08955005,
    0x08975804, 0x0897d005, 0x08982000, 0x08986801, 0x08988801, 0x08994800, 0x08998800, 0x0899a000,
    0x0899d000, 0x089a2801, 0x089a4801, 0x089a7001, 0x089a8805, 0x089ac004, 0x089b2001, 0x089b6802,
    0x089ba88a, 0x08a2e000, 0x08a3101d, 0x08a64007, 0x08a6d0a5, 0x08adb001, 0x08aef021, 0x08b2280a,
    0x08b2d005, 0x08b36812, 0x08b5d005, 0x08b65035, 0x08b8d801, 0x08b96003, 0x08ba38b8, 0x08c1e063,
    0x08c7980b, 0x08c83801, 0x08c85001, 0x08c8a000, 0x08c8b800, 0x08c9b000, 0x08c9c801, 0x08ca3808,
    0x08cad045, 0x08cd4001, 0x08cec001, 0x08cf281a, 0x08d24007, 0x08d5180c, 0x08d7c906, 0x08e04800,
    0x08e1b800, 0x08e23009, 0x08e36802, 0x08e48001, 0x08e54000, 0x08e5b848, 0x08e83800, 0x08e85000,
    0x08e9b802, 0x08e9d800, 0x08e9f000, 0x08ea4007, 0x08ead005, 0x08eb3000, 0x08eb4800, 0x08ec7800,
    0x08ec9000, 0x08ecc806, 0x08ed5135, 0x08f7c8b6, 0x08fd880e, 0x08ff900c, 0x091cd065, 0x09237800,
    0x0923a80a, 0x097f980c, 0x09a17800, 0x0b51c806, 0x0b52f800, 0x0b535003, 0x0b55f800, 0x0b565005,
    0x0b577001, 0x0b57b009, 0x0b5a3009, 0x0b5ad000, 0x0b5b1000, 0x0b5bc004, 0x0b5c82af, 0x0b74d864,
    0x0b7a5803, 0x0b7c4006, 0x0b7d004f, 0x0de35804, 0x0de3e802, 0x0de44806, 0x0de4d001, 0x0e797001,
    0x0e7a3808, 0x0e7e203b, 0x0e87b009, 0x0e893801, 0x0e8f5814, 0x0e923099, 0x0e97a00b, 0x0e9ab808,
    0x0e9bc886, 0x0ea2a800, 0x0ea4e800, 0x0ea50001, 0x0ea51801, 0x0ea53801, 0x0ea56800, 0x0ea5d000,
    0x0ea5e000, 0x0ea62000, 0x0ea83000, 0x0ea85801, 0x0ea8a800, 0x0ea8e800, 0x0ea9d000, 0x0ea9f800,
    0x0eaa2800, 0x0eaa3802, 0x0eaa8800, 0x0eb53001, 0x0ebe6001, 0x0ed4600e, 0x0ed50000, 0x0ed5844f,
    0x0ef8f8e0, 0x0f003800, 0x0f00c801, 0x0f011000, 0x0f012800, 0x0f0158d4, 0x0f096802, 0x0f09f001,
    0x0f0a5003, 0x0f0a813f, 0x0f157810, 0x0f17d004, 0x0f1804df, 0x0f3f3800, 0x0f3f6000, 0x0f3f7800,
    0x0f3ff800, 0x0f462801, 0x0f46b828, 0x0f4a6003, 0x0f4ad003, 0x0f4b0310, 0x0f65a84b, 0x0f69f0c1,
    0x0f702000, 0x0f710000, 0x0f711800, 0x0f712801, 0x0f714000, 0x0f719800, 0x0f71c000, 0x0f71d000,
    0x0f71e005, 0x0f721803, 0x0f724000, 0x0f725000, 0x0f726000, 0x0f728000, 0x0f729800, 0x0f72a801,
    0x0f72c000, 0x0f72d000, 0x0f72e000, 0x0f72f000, 0x0f730000, 0x0f731800, 0x0f732801, 0x0f735800,
    0x0f739800, 0x0f73c000, 0x0f73e800, 0x0f73f800, 0x0f745000, 0x0f74e004, 0x0f752000, 0x0f755000,
    0x0f75e033, 0x0f77910d, 0x0f802000, 0x0f816003, 0x0f84a00b, 0x0f857801, 0x0f860000, 0x0f867801,
    0x0f87b009, 0x0f8c7000, 0x0f8c8809, 0x0f8d7037, 0x0f900120, 0x0f996808, 0x0f99b845, 0x0f9bf015,
    0x0f9d002a, 0x0f9e7804, 0x0f9f0010, 0x0f9fa000, 0x0f9fc046, 0x0fa20000, 0x0fa210ba, 0x0fa7f83e,
    0x0faa5803, 0x0faa8017, 0x0fabd000, 0x0faca801, 0x0fad2000, 0x0fafd854, 0x0fb40045, 0x0fb66000,
    0x0fb68002, 0x0fb6a80a, 0x0fb75804, 0x0fb7a00b, 0x0fbba00b, 0x0fbec826, 0x0fc06003, 0x0fc24007,
    0x0fc2d005, 0x0fc44007, 0x0fc57001, 0x0fc5904d, 0x0fc8602e, 0x0fc9e009, 0x0fca38b8, 0x0fd2a00b,
    0x0fd37091, 0x0fdc9800, 0x0fde5824, 0x7000101d, 0x7004007f, 0x7ffff001, 0x87fff001,
];

const PY_DIGIT_RANGES: &[u32] = &[
    0x00018009, 0x00059001, 0x0005c800, 0x00330009, 0x00378009, 0x003e0009, 0x004b3009, 0x004f3009,
    0x00533009, 0x00573009, 0x005b3009, 0x005f3009, 0x00633009, 0x00673009, 0x006b3009, 0x006f3009,
    0x00728009, 0x00768009, 0x00790009, 0x00820009, 0x00848009, 0x009b4808, 0x00bf0009, 0x00c08009,
    0x00ca3009, 0x00ce800a, 0x00d40009, 0x00d48009, 0x00da8009, 0x00dd8009, 0x00e20009, 0x00e28009,
    0x01038000, 0x0103a005, 0x01040009, 0x01230008, 0x0123a008, 0x01244008, 0x01275000, 0x0127a808,
    0x0127f800, 0x013bb008, 0x013c0008, 0x013c5008, 0x05310009, 0x05468009, 0x05480009, 0x054e8009,
    0x054f8009, 0x05528009, 0x055f8009, 0x07f88009, 0x08250009, 0x08520003, 0x08698009, 0x08730008,
    0x08829008, 0x08833009, 0x08878009, 0x0889b009, 0x088e8009, 0x08978009, 0x08a28009, 0x08a68009,
    0x08b28009, 0x08b60009, 0x08b98009, 0x08c70009, 0x08ca8009, 0x08e28009, 0x08ea8009, 0x08ed0009,
    0x0b530009, 0x0b560009, 0x0b5a8009, 0x0ebe7031, 0x0f0a0009, 0x0f178009, 0x0f4a8009, 0x0f88000a,
    0x0fdf8009,
];

#[inline]
fn in_packed_ranges(table: &[u32], cp: u32) -> bool {
    let key = (cp << 11) | 0x7ff;
    let idx = table.partition_point(|&entry| entry <= key);
    if idx == 0 {
        return false;
    }
    let entry = table[idx - 1];
    let start = entry >> 11;
    cp <= start + (entry & 0x7ff)
}

#[inline]
fn char_display_width(ch: char) -> usize {
    let cp = ch as u32;
    if cp < 0x80 {
        return 1;
    }
    if in_packed_ranges(ZERO_WIDTH_RANGES, cp) {
        return 0;
    }
    for &(start, end) in WIDE_LARGE_RANGES {
        if cp < start {
            break;
        }
        if cp <= end {
            return 2;
        }
    }
    if in_packed_ranges(WIDE_SMALL_RANGES, cp) {
        2
    } else {
        1
    }
}

#[inline]
fn is_py_space(ch: char) -> bool {
    matches!(
        ch,
        '\t'..='\r'
            | '\u{001c}'..='\u{0020}'
            | '\u{0085}'
            | '\u{00a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
    )
}

#[inline]
fn py_strip(s: &str) -> &str {
    s.trim_matches(is_py_space)
}

#[inline]
fn py_rstrip(s: &str) -> &str {
    s.trim_end_matches(is_py_space)
}

#[inline]
fn is_py_digit(ch: char) -> bool {
    let cp = ch as u32;
    if cp < 0x80 {
        return ch.is_ascii_digit();
    }
    in_packed_ranges(PY_DIGIT_RANGES, cp)
}

#[inline]
fn eq_py_re_ignorecase(ch: char, ascii_lower: u8) -> bool {
    if ch.is_ascii() {
        ch.to_ascii_lowercase() as u8 == ascii_lower
    } else {
        matches!(
            (ascii_lower, ch),
            (b'i', '\u{0130}' | '\u{0131}') | (b'k', '\u{212a}') | (b's', '\u{017f}')
        )
    }
}

fn display_width_usize(text: &str) -> usize {
    text.chars().map(char_display_width).sum()
}

fn normalize_policy_str(policy: &str) -> &'static str {
    let trimmed = py_strip(policy);
    if trimmed.eq_ignore_ascii_case(TABLE_POLICY_OFF) {
        TABLE_POLICY_OFF
    } else if trimmed.eq_ignore_ascii_case(TABLE_POLICY_CARDS) {
        TABLE_POLICY_CARDS
    } else if trimmed.eq_ignore_ascii_case(TABLE_POLICY_GRID) {
        TABLE_POLICY_GRID
    } else if trimmed.eq_ignore_ascii_case(TABLE_POLICY_NATIVE) {
        TABLE_POLICY_NATIVE
    } else {
        TABLE_POLICY_AUTO
    }
}

fn resolve_policy_str(policy: &str, native_tables: bool) -> &'static str {
    let resolved = normalize_policy_str(policy);
    if resolved == TABLE_POLICY_NATIVE {
        if native_tables {
            TABLE_POLICY_OFF
        } else {
            TABLE_POLICY_CARDS
        }
    } else if resolved == TABLE_POLICY_AUTO && native_tables {
        TABLE_POLICY_OFF
    } else {
        resolved
    }
}

/// Port of `display_width` (`tables.py:203`).
pub fn display_width(text: String) -> Result<i64, String> {
    Ok(display_width_usize(&text) as i64)
}

/// Port of `normalize_table_policy` (`tables.py:221`).
pub fn normalize_table_policy(policy: String) -> Result<String, String> {
    Ok(normalize_policy_str(&policy).to_string())
}

/// Port of `resolve_table_policy` (`tables.py:232`).
pub fn resolve_table_policy(policy: String, native_tables: bool) -> Result<String, String> {
    Ok(resolve_policy_str(&policy, native_tables).to_string())
}

/// Port of `render_tables` (`tables.py:255`).
///
/// `native_tables` defaults to `False` in the source.
///
/// `r#final` defaults to `True` in the source.
pub fn render_tables(
    text: String,
    policy: String,
    native_tables: bool,
    r#final: bool,
) -> Result<String, String> {
    let (rendered, _) = render_tables_core(&text, &policy, native_tables, r#final);
    Ok(rendered)
}

/// Port of `render_tables_with_metadata` (`tables.py:280`).
///
/// `native_tables` defaults to `False` in the source.
///
/// `r#final` defaults to `True` in the source.
pub fn render_tables_with_metadata(
    text: String,
    policy: String,
    native_tables: bool,
    r#final: bool,
) -> Result<serde_json::Value, String> {
    let (rendered, has_generated_grid) = render_tables_core(&text, &policy, native_tables, r#final);
    Ok(serde_json::json!({ "$tuple": [rendered, has_generated_grid] }))
}

fn render_tables_core(
    text: &str,
    policy: &str,
    native_tables: bool,
    is_final: bool,
) -> (String, bool) {
    let resolved = resolve_policy_str(policy, native_tables);
    if resolved == TABLE_POLICY_OFF || text.is_empty() || !text.contains('|') {
        return (text.to_string(), false);
    }

    let lines: Vec<&str> = text.split('\n').collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut has_generated_grid = false;
    let mut fence_run = 0usize;
    let mut fence_char = '\0';
    let mut fence_min_indent = 0usize;
    let mut fence_max_indent = MAX_INDENT;
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let (run, ch, rest, close_min_indent, close_max_indent) = fence_delimiter(
            line,
            if fence_run > 0 { fence_min_indent } else { 0 },
            if fence_run > 0 {
                fence_max_indent
            } else {
                MAX_INDENT
            },
            fence_run == 0,
        );
        if fence_run > 0 {
            out.push(line.to_string());
            if ch == fence_char && run >= fence_run && py_strip(rest).is_empty() {
                fence_run = 0;
                fence_char = '\0';
                fence_min_indent = 0;
                fence_max_indent = MAX_INDENT;
            }
            i += 1;
            continue;
        }
        if run > 0 && !(ch == '`' && rest.contains('`')) {
            fence_run = run;
            fence_char = ch;
            fence_min_indent = close_min_indent;
            fence_max_indent = close_max_indent;
            out.push(line.to_string());
            i += 1;
            continue;
        }
        if let Some(html_end) = html_block_end(&lines, i) {
            out.extend(lines[i..html_end].iter().map(|s| (*s).to_string()));
            i = html_end;
            continue;
        }
        let Some(end) = table_run_end(&lines, i) else {
            out.push(line.to_string());
            i += 1;
            continue;
        };
        let trailing_unterminated = end == lines.len() - 1 && !text.ends_with('\n');
        if !is_final
            && (trailing_unterminated || lines[end..].iter().all(|ln| py_strip(ln).is_empty()))
        {
            out.extend(lines[i..].iter().map(|s| (*s).to_string()));
            i = lines.len();
            continue;
        }
        let (rendered, generated_grid) = render_run(&lines[i..end], resolved);
        out.extend(rendered);
        has_generated_grid = has_generated_grid || generated_grid;
        i = end;
    }

    (out.join("\n"), has_generated_grid)
}

// -- fence + table grammar -------------------------------------------------

fn leading_indent_columns(line: &str) -> (usize, &str) {
    let mut columns = 0usize;
    let mut index = 0usize;
    let bytes = line.as_bytes();
    while index < bytes.len() {
        match bytes[index] {
            b' ' => columns += 1,
            b'\t' => columns += 4 - (columns % 4),
            _ => break,
        }
        index += 1;
    }
    (columns, &line[index..])
}

fn fence_parts(content: &str) -> (usize, char, &str) {
    let Some(&first) = content.as_bytes().first() else {
        return (0, '\0', "");
    };
    if first != b'`' && first != b'~' {
        return (0, '\0', "");
    }
    let run = content.bytes().take_while(|&b| b == first).count();
    if run < 3 {
        return (0, '\0', "");
    }
    (run, first as char, &content[run..])
}

/// Returns `(marker_chars, marker_bytes)` after one CommonMark list marker, if present.
fn list_marker_end(content: &str) -> Option<(usize, usize)> {
    let bytes = content.as_bytes();
    if bytes.len() >= 2
        && matches!(bytes[0], b'-' | b'+' | b'*')
        && matches!(bytes[1], b' ' | b'\t')
    {
        return Some((1, 1));
    }

    let mut digits = 0usize;
    let mut digit_end_byte = 0usize;
    for (idx, ch) in content.char_indices() {
        if digits < 9 && is_py_digit(ch) {
            digits += 1;
            digit_end_byte = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    if digits > 0
        && let Some(rest) = content.as_bytes().get(digit_end_byte..)
        && rest.len() >= 2
        && matches!(rest[0], b'.' | b')')
        && matches!(rest[1], b' ' | b'\t')
    {
        return Some((digits + 1, digit_end_byte + 1));
    }
    None
}

fn strip_list_container(indent: usize, content: &str) -> Option<(usize, &str)> {
    let (marker_chars, marker_bytes) = list_marker_end(content)?;
    let mut index = marker_bytes;
    let mut column = indent + marker_chars;
    let marker_column = column;
    let bytes = content.as_bytes();
    while index < bytes.len() {
        match bytes[index] {
            b' ' => column += 1,
            b'\t' => column += 4 - (column % 4),
            _ => break,
        }
        index += 1;
    }
    if !(1..=4).contains(&(column - marker_column)) {
        return None;
    }
    Some((column, &content[index..]))
}

fn fence_delimiter(
    line: &str,
    min_indent: usize,
    max_indent: usize,
    allow_list_container: bool,
) -> (usize, char, &str, usize, usize) {
    let (indent, stripped) = leading_indent_columns(line);
    if min_indent <= indent && indent <= max_indent {
        let (run, ch, rest) = fence_parts(stripped);
        if run > 0 {
            return (run, ch, rest, min_indent, max_indent);
        }
    }

    if !allow_list_container || indent > MAX_INDENT {
        return (0, '\0', "", min_indent, max_indent);
    }

    let Some((column, rest_after_marker)) = strip_list_container(indent, stripped) else {
        return (0, '\0', "", min_indent, max_indent);
    };
    let (run, ch, rest) = fence_parts(rest_after_marker);
    if run == 0 {
        return (0, '\0', "", min_indent, max_indent);
    }
    (run, ch, rest, column, column + MAX_INDENT)
}

fn matches_block_html_start(content: &str) -> bool {
    let Some(rest) = content.strip_prefix('<') else {
        return false;
    };
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    for tag in BLOCK_HTML_TAGS {
        let mut chars = rest.char_indices();
        let mut matched = true;
        let mut end_byte = 0usize;
        for &tb in tag.as_bytes() {
            match chars.next() {
                Some((idx, ch)) if eq_py_re_ignorecase(ch, tb) => {
                    end_byte = idx + ch.len_utf8();
                }
                _ => {
                    matched = false;
                    break;
                }
            }
        }
        if matched {
            let after = &rest[end_byte..];
            if after.is_empty()
                || after.starts_with(' ')
                || after.starts_with('\t')
                || after.starts_with('>')
                || after.starts_with("/>")
            {
                return true;
            }
        }
    }
    false
}

fn is_unquoted_attr_bad(b: u8) -> bool {
    matches!(b, b' ' | b'"' | b'\'' | b'=' | b'<' | b'>' | b'`')
}

fn matches_complete_html_tag(content: &str) -> bool {
    let trimmed = content.trim_end_matches([' ', '\t']);
    let b = trimmed.as_bytes();
    let n = b.len();
    if n < 3 || b[0] != b'<' || b[n - 1] != b'>' {
        return false;
    }
    if b[1] == b'/' {
        if n < 4 || !b[2].is_ascii_alphabetic() {
            return false;
        }
        let mut i = 3usize;
        while i < n - 1 && (b[i].is_ascii_alphanumeric() || b[i] == b'-') {
            i += 1;
        }
        while i < n - 1 && matches!(b[i], b' ' | b'\t') {
            i += 1;
        }
        return i == n - 1;
    }
    if !b[1].is_ascii_alphabetic() {
        return false;
    }
    let mut start_pos = 2usize;
    while start_pos < n - 1 && (b[start_pos].is_ascii_alphanumeric() || b[start_pos] == b'-') {
        start_pos += 1;
    }

    let mut visited = vec![false; n];
    let mut stack = vec![start_pos];
    visited[start_pos] = true;

    while let Some(pos) = stack.pop() {
        let mut j = pos;
        while j < n - 1 && matches!(b[j], b' ' | b'\t') {
            j += 1;
        }
        if j == n - 1 || (j == n - 2 && b[j] == b'/') {
            return true;
        }
        if j == pos || !(b[j].is_ascii_alphabetic() || matches!(b[j], b'_' | b':')) {
            continue;
        }
        let mut k = j + 1;
        while k < n - 1
            && (b[k].is_ascii_alphanumeric() || matches!(b[k], b'_' | b'.' | b':' | b'-'))
        {
            k += 1;
        }
        let after_name = k;
        let mut eq = after_name;
        while eq < n - 1 && matches!(b[eq], b' ' | b'\t') {
            eq += 1;
        }
        if eq >= n - 1 || b[eq] != b'=' {
            if !visited[after_name] {
                visited[after_name] = true;
                stack.push(after_name);
            }
            continue;
        }
        let after_eq = eq + 1;
        let mut q = after_eq;
        while q < n - 1 && matches!(b[q], b' ' | b'\t') {
            q += 1;
        }
        if q < n - 1 && matches!(b[q], b'\'' | b'"') {
            let quote = b[q];
            let mut c = q + 1;
            while c < n && b[c] != quote {
                c += 1;
            }
            if c < n - 1 {
                let nxt = c + 1;
                if !visited[nxt] {
                    visited[nxt] = true;
                    stack.push(nxt);
                }
            }
        }

        let mut u = after_eq;
        while u < n - 1 {
            if b[u] == b' ' {
                u += 1;
                continue;
            }
            if is_unquoted_attr_bad(b[u]) {
                break;
            }
            let mut end = u + 1;
            let mut all_tabs = b[u] == b'\t';
            while end < n - 1 && !is_unquoted_attr_bad(b[end]) {
                if b[end] != b'\t' {
                    all_tabs = false;
                }
                end += 1;
            }
            if !visited[end] {
                visited[end] = true;
                stack.push(end);
            }
            for p in (u + 1)..end {
                if b[p] == b'\t' && !visited[p] {
                    visited[p] = true;
                    stack.push(p);
                }
            }
            if all_tabs {
                u = end;
            } else {
                break;
            }
        }
    }
    false
}

fn html_block_marker(content: &str) -> Option<(&'static str, bool)> {
    let bytes = content.as_bytes();
    for (prefix, close) in RAW_HTML_TAGS {
        let p = prefix.as_bytes();
        if bytes.len() >= p.len()
            && bytes[..p.len()].eq_ignore_ascii_case(p)
            && bytes
                .get(p.len())
                .is_none_or(|&next| matches!(next, b' ' | b'\t' | b'>'))
        {
            return Some((close, true));
        }
    }

    if content.starts_with("<!--") {
        return Some(("-->", false));
    }
    if content.starts_with("<?") {
        return Some(("?>", false));
    }
    if content.starts_with("<![CDATA[") {
        return Some(("]]>", false));
    }
    if content.starts_with("<!") && bytes.get(2).is_some_and(u8::is_ascii_uppercase) {
        return Some((">", false));
    }
    if matches_block_html_start(content) || matches_complete_html_tag(content) {
        return Some(("", false));
    }
    None
}

fn html_block_opener(line: &str) -> Option<(&'static str, bool)> {
    let (indent, content) = leading_indent_columns(line);
    if indent > MAX_INDENT {
        return None;
    }
    if let Some(direct) = html_block_marker(content) {
        return Some(direct);
    }
    let (_, rest) = strip_list_container(indent, content)?;
    html_block_marker(rest)
}

fn contains_ascii_ignore_case(haystack: &str, needle_lower: &str) -> bool {
    let h = haystack.as_bytes();
    let n = needle_lower.as_bytes();
    if n.is_empty() {
        return true;
    }
    h.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n))
}

fn html_block_end(lines: &[&str], start: usize) -> Option<usize> {
    let (marker, case_insensitive) = html_block_opener(lines[start])?;
    if !marker.is_empty() {
        for (offset, line) in lines[start..].iter().enumerate() {
            let found = if case_insensitive {
                contains_ascii_ignore_case(line, marker)
            } else {
                line.contains(marker)
            };
            if found {
                return Some(start + offset + 1);
            }
        }
        return Some(lines.len());
    }

    let mut end = start + 1;
    while end < lines.len() && !py_strip(lines[end]).is_empty() {
        end += 1;
    }
    Some(end)
}

fn code_spans(row: &str) -> Vec<(usize, usize)> {
    let bytes = row.as_bytes();
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let start = i;
            while i < bytes.len() && bytes[i] == b'`' {
                i += 1;
            }
            runs.push((start, i));
        } else {
            i += 1;
        }
    }
    let mut by_length: HashMap<usize, Vec<usize>> = HashMap::new();
    for (index, &(start, end)) in runs.iter().enumerate() {
        by_length.entry(end - start).or_default().push(index);
    }
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut outside = 0usize;
    let mut opener = 0usize;
    while opener < runs.len() {
        let (mut start, end) = runs[opener];
        let mut backslashes = start;
        while backslashes > outside && bytes[backslashes - 1] == b'\\' {
            backslashes -= 1;
        }
        if (start - backslashes) % 2 == 1 {
            start += 1;
        }
        let found_closer = if start < end {
            by_length.get(&(end - start)).and_then(|candidates| {
                let later = candidates.partition_point(|&idx| idx <= opener);
                candidates.get(later).copied()
            })
        } else {
            None
        };
        let Some(closer) = found_closer else {
            opener += 1;
            continue;
        };
        let close_end = runs[closer].1;
        spans.push((start, close_end));
        outside = close_end;
        opener = closer + 1;
    }
    spans
}

fn in_cell_code_spans(row: &str) -> Vec<(usize, usize)> {
    let mut kept = Vec::new();
    for (start, end) in code_spans(row) {
        let span = &row[start..end];
        let ticks = span.bytes().take_while(|&b| b == b'`').count();
        let inner = span
            .get(ticks..span.len().saturating_sub(ticks))
            .unwrap_or("");
        let padded = inner.starts_with([' ', '\t']) && inner.ends_with([' ', '\t']);
        if padded && inner.contains('|') && inner.trim_matches([' ', '\t', '|']).is_empty() {
            continue;
        }
        kept.push((start, end));
    }
    kept
}

fn row_cells(row: &str, gfm_boundaries: bool) -> Vec<String> {
    let spans = if gfm_boundaries {
        Vec::new()
    } else {
        in_cell_code_spans(row)
    };
    let mut cells: Vec<String> = Vec::new();
    let mut buf = String::new();
    let mut escaped = false;
    let mut span_idx = 0usize;
    for (pos, ch) in row.char_indices() {
        while span_idx < spans.len() && spans[span_idx].1 <= pos {
            span_idx += 1;
        }
        let in_span = span_idx < spans.len() && spans[span_idx].0 <= pos;
        if escaped {
            buf.push(ch);
            escaped = false;
        } else if ch == '\\' && !in_span {
            buf.push(ch);
            escaped = true;
        } else if ch == '|' && !in_span {
            cells.push(std::mem::take(&mut buf));
        } else {
            buf.push(ch);
        }
    }
    cells.push(buf);
    cells
}

fn trim_outer(cells: &[String]) -> &[String] {
    let mut slice = cells;
    if slice.len() > 1 && py_strip(&slice[0]).is_empty() {
        slice = &slice[1..];
    }
    if slice.len() > 1 && py_strip(&slice[slice.len() - 1]).is_empty() {
        slice = &slice[..slice.len() - 1];
    }
    slice
}

fn cells_of_row(row: &str) -> Vec<String> {
    let raw = row_cells(py_strip(row), false);
    trim_outer(&raw)
        .iter()
        .map(|c| py_strip(c).replace("\\|", "|"))
        .collect()
}

fn cell_count(row: &str) -> usize {
    let raw = row_cells(py_strip(row), true);
    trim_outer(&raw).len()
}

fn is_markdown_block_starter(content: &str) -> bool {
    if content.starts_with('>') || list_marker_end(content).is_some() {
        return true;
    }
    let hashes = content.bytes().take_while(|&b| b == b'#').count();
    (1..=6).contains(&hashes)
        && content
            .as_bytes()
            .get(hashes)
            .is_none_or(|&b| matches!(b, b' ' | b'\t'))
}

fn is_delimiter_cell(cell: &str) -> bool {
    let s = py_strip(cell);
    let s = s.strip_prefix(':').unwrap_or(s);
    let s = s.strip_suffix(':').unwrap_or(s);
    !s.is_empty() && s.bytes().all(|b| b == b'-')
}

fn is_separator_row(line: &str) -> bool {
    let (indent, content) = leading_indent_columns(line);
    if indent > MAX_INDENT {
        return false;
    }
    let stripped = py_strip(content);
    if stripped.is_empty() || is_markdown_block_starter(stripped) {
        return false;
    }
    if !stripped
        .bytes()
        .all(|b| matches!(b, b'-' | b':' | b'|' | b' ' | b'\t'))
    {
        return false;
    }
    if !stripped.contains('-') || !stripped.contains('|') {
        return false;
    }
    let raw = row_cells(stripped, false);
    let cells = trim_outer(&raw);
    !cells.is_empty() && cells.iter().all(|cell| is_delimiter_cell(cell))
}

fn is_row_candidate(line: &str) -> bool {
    if !line.contains('|') {
        return false;
    }
    let (indent, stripped) = leading_indent_columns(line);
    if indent > MAX_INDENT {
        return false;
    }
    if is_markdown_block_starter(stripped) {
        return false;
    }
    if stripped.starts_with("[OPTIONS") || stripped.starts_with("[STEERING") {
        return false;
    }
    if html_block_opener(line).is_some() {
        return false;
    }
    fence_delimiter(line, 0, MAX_INDENT, false).0 == 0
}

fn table_run_end(lines: &[&str], start: usize) -> Option<usize> {
    if start + 1 >= lines.len() {
        return None;
    }
    let header = lines[start];
    if !is_row_candidate(header) || is_separator_row(header) {
        return None;
    }
    let separator = lines[start + 1];
    if !is_separator_row(separator) {
        return None;
    }
    let gfm_width = cell_count(header);
    if gfm_width != cell_count(separator) || gfm_width != cells_of_row(header).len() {
        return None;
    }
    let mut end = start + 2;
    while end < lines.len() && is_row_candidate(lines[end]) {
        end += 1;
    }
    Some(end)
}

// -- renderings ------------------------------------------------------------

fn normalize_row(mut cells: Vec<String>, width: usize) -> Vec<String> {
    if cells.len() < width {
        cells.resize_with(width, String::new);
    } else {
        cells.truncate(width);
    }
    cells
}

fn column_widths(header: &[String], body: &[Vec<String>]) -> Vec<usize> {
    let mut widths: Vec<usize> = header.iter().map(|c| display_width_usize(c)).collect();
    for row in body {
        for (idx, cell) in row.iter().enumerate() {
            if let Some(w) = widths.get_mut(idx) {
                *w = (*w).max(display_width_usize(cell));
            }
        }
    }
    widths
}

fn grid_display_width(columns: &[usize]) -> usize {
    if columns.is_empty() {
        return 0;
    }
    columns.iter().sum::<usize>() + GRID_SEP_WIDTH * (columns.len() - 1)
}

fn pad_cell(cell: &str, width: usize) -> String {
    let pad = width.saturating_sub(display_width_usize(cell));
    let mut out = String::with_capacity(cell.len() + pad);
    out.push_str(cell);
    for _ in 0..pad {
        out.push(' ');
    }
    out
}

fn longest_backtick_run(lines: &[String]) -> usize {
    let mut longest = 0usize;
    for line in lines {
        let mut current = 0usize;
        for b in line.bytes() {
            if b == b'`' {
                current += 1;
                if current > longest {
                    longest = current;
                }
            } else {
                current = 0;
            }
        }
    }
    longest
}

fn format_grid_row(row: &[String], columns: &[usize]) -> String {
    let joined = row
        .iter()
        .zip(columns.iter())
        .map(|(c, &w)| pad_cell(c, w))
        .collect::<Vec<_>>()
        .join(GRID_SEP);
    py_rstrip(&joined).to_string()
}

fn grid_lines(header: &[String], body: &[Vec<String>]) -> Vec<String> {
    let columns = column_widths(header, body);
    let mut content = Vec::with_capacity(body.len() + 2);
    content.push(format_grid_row(header, &columns));
    content.push(
        columns
            .iter()
            .map(|&w| "-".repeat(w))
            .collect::<Vec<_>>()
            .join("-+-"),
    );
    for row in body {
        content.push(format_grid_row(row, &columns));
    }
    let fence = "`".repeat(3.max(longest_backtick_run(&content) + 1));
    let mut out = Vec::with_capacity(content.len() + 2);
    out.push(fence.clone());
    out.extend(content);
    out.push(fence);
    out
}

fn card_lines(header: &[String], body: &[Vec<String>]) -> Vec<String> {
    let mut cards: Vec<Vec<String>> = Vec::with_capacity(body.len());
    for row in body {
        let mut card = Vec::new();
        if let Some(heading) = row.first()
            && !heading.is_empty()
        {
            card.push(format!("**{heading}**"));
        }
        for (idx, value) in row.iter().enumerate().skip(1) {
            if value.is_empty() {
                continue;
            }
            let label = header.get(idx).map_or("", String::as_str);
            if label.is_empty() {
                card.push(format!("- {value}"));
            } else {
                card.push(format!("- {label}: {value}"));
            }
        }
        cards.push(card);
    }

    if cards.iter().all(Vec::is_empty) {
        return Vec::new();
    }

    let mut lines = Vec::new();
    for card in cards {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        if card.is_empty() {
            lines.push("\u{2014}".to_string());
        } else {
            lines.extend(card);
        }
    }
    lines
}

fn render_run(run: &[&str], policy: &str) -> (Vec<String>, bool) {
    let (_, header_content) = leading_indent_columns(run[0]);
    let prefix = &run[0][..run[0].len() - header_content.len()];
    let header = cells_of_row(run[0]);
    let width = header.len();
    let body: Vec<Vec<String>> = run[2..]
        .iter()
        .map(|row| normalize_row(cells_of_row(row), width))
        .collect();

    let mut render_as_grid = body.is_empty() || policy == TABLE_POLICY_GRID;
    if !render_as_grid && policy != TABLE_POLICY_CARDS {
        let columns = column_widths(&header, &body);
        render_as_grid = grid_display_width(&columns) <= GRID_MAX_DISPLAY_COLUMNS;
    }

    let rendered = if render_as_grid {
        grid_lines(&header, &body)
    } else {
        let cards = card_lines(&header, &body);
        if cards.is_empty() {
            render_as_grid = true;
            grid_lines(&header, &body)
        } else {
            cards
        }
    };

    let prefixed = rendered
        .into_iter()
        .map(|line| {
            if line.is_empty() {
                line
            } else {
                format!("{prefix}{line}")
            }
        })
        .collect();
    (prefixed, render_as_grid)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    const PROVIDER_TABLE: &str =
        "| Provider | Auth | Status |\n| --- | --- | --- |\n| GitHub | OAuth app | Gated |";
    const WIDE_TABLE: &str = "| Provider | Auth | Status | Notes |\n| --- | --- | --- |\n| GitHub | OAuth app | Gated | needs an installed app first |";

    #[test]
    fn display_width_unicode_rules() {
        assert_eq!(display_width("Provider".into()), Ok(8));
        assert_eq!(display_width("e\u{0301}".into()), Ok(1));
        assert_eq!(display_width("\u{4f60}\u{597d}".into()), Ok(4));
        assert_eq!(display_width("\u{ff21}".into()), Ok(2));
        assert_eq!(display_width("a\u{200b}b".into()), Ok(2));
        assert_eq!(display_width("\u{feff}".into()), Ok(0));
        assert_eq!(display_width("\u{ff71}".into()), Ok(1));
        assert_eq!(
            display_width("one\r\ntwo\u{2028}three\u{2026}four".into()),
            Ok(19)
        );
        assert_eq!(display_width("emoji 👍🏽 mix".into()), Ok(14));
        assert_eq!(
            display_width("👨\u{200d}👩\u{200d}👧 family".into()),
            Ok(13)
        );
    }

    #[test]
    fn policy_normalization_and_resolution() {
        assert_eq!(
            normalize_table_policy("  CARDS ".into()),
            Ok("cards".into())
        );
        assert_eq!(normalize_table_policy("unknown".into()), Ok("auto".into()));
        assert_eq!(
            resolve_table_policy("native".into(), true),
            Ok("off".into())
        );
        assert_eq!(
            resolve_table_policy("native".into(), false),
            Ok("cards".into())
        );
        assert_eq!(resolve_table_policy("auto".into(), true), Ok("off".into()));
        assert_eq!(resolve_table_policy("grid".into(), true), Ok("grid".into()));
    }

    #[test]
    fn renders_grid_and_cards_and_metadata() {
        let expected_grid = "```\nProvider | Auth      | Status\n---------+-----------+-------\nGitHub   | OAuth app | Gated\n```";
        let expected_cards = "**GitHub**\n- Auth: OAuth app\n- Status: Gated";
        assert_eq!(
            render_tables(PROVIDER_TABLE.into(), "auto".into(), false, true),
            Ok(expected_grid.into())
        );
        assert_eq!(
            render_tables(PROVIDER_TABLE.into(), "cards".into(), false, true),
            Ok(expected_cards.into())
        );
        assert_eq!(
            render_tables(PROVIDER_TABLE.into(), "native".into(), false, true),
            Ok(expected_cards.into())
        );
        let wide_fixed = "| Provider | Auth | Status | Notes |\n| --- | --- | --- | --- |\n| GitHub | OAuth app | Gated | needs an installed app first |";
        let out = render_tables(wide_fixed.into(), "auto".into(), false, true);
        assert_eq!(
            out,
            Ok("**GitHub**\n- Auth: OAuth app\n- Status: Gated\n- Notes: needs an installed app first".into())
        );
        assert_eq!(
            render_tables(WIDE_TABLE.into(), "auto".into(), false, true),
            Ok(WIDE_TABLE.into())
        );
        assert_eq!(
            render_tables_with_metadata(PROVIDER_TABLE.into(), "auto".into(), false, true),
            Ok(serde_json::json!({ "$tuple": [expected_grid, true] }))
        );
    }

    #[test]
    fn fences_html_escapes_streaming_and_idempotence() {
        let fenced = format!("````markdown\n```\n{PROVIDER_TABLE}\n```\n````");
        assert_eq!(
            render_tables(fenced.clone(), "auto".into(), false, true),
            Ok(fenced)
        );
        let html =
            format!("<SCRIPT type=\"text/plain\">\n{PROVIDER_TABLE}\n</sCrIpT>\n{PROVIDER_TABLE}");
        let html_out = render_tables(html, "auto".into(), false, true);
        assert!(html_out.is_ok_and(|s| s.starts_with("<SCRIPT") && s.ends_with("```")));

        let streaming = format!("{PROVIDER_TABLE}\n\n");
        assert_eq!(
            render_tables(streaming.clone(), "auto".into(), false, false),
            Ok(streaming)
        );
        let code_pipe = "| Expr | Meaning |\n| --- | --- |\n| `a|b` | either |\n| ` | ` | split |";
        assert_eq!(
            render_tables(code_pipe.into(), "cards".into(), false, true),
            Ok("**`a|b`**\n- Meaning: either\n\n**`**\n- Meaning: `".into())
        );
        let backticks = "| Value |\n| --- |\n| ``` |";
        assert_eq!(
            render_tables(backticks.into(), "grid".into(), false, true),
            Ok("````\nValue\n-----\n```\n````".into())
        );
    }
}
