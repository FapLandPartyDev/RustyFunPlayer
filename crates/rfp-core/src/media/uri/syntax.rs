//! Default UriParser catalog and flags from dotnet/runtime v9.0.0
//! System/UriSyntax.cs (MIT). Registered user parsers are a separate boundary.

pub const MUST_HAVE_AUTHORITY: u32 = 0x1;
pub const OPTIONAL_AUTHORITY: u32 = 0x2;
pub const MAY_HAVE_USER_INFO: u32 = 0x4;
pub const MAY_HAVE_PORT: u32 = 0x8;
pub const MAY_HAVE_PATH: u32 = 0x10;
pub const MAY_HAVE_QUERY: u32 = 0x20;
pub const MAY_HAVE_FRAGMENT: u32 = 0x40;
pub const ALLOW_EMPTY_HOST: u32 = 0x80;
pub const ALLOW_UNC_HOST: u32 = 0x100;
pub const ALLOW_DNS_HOST: u32 = 0x200;
pub const ALLOW_IPV4_HOST: u32 = 0x400;
pub const ALLOW_IPV6_HOST: u32 = 0x800;
pub const ALLOW_ANY_OTHER_HOST: u32 = 0x1000;
pub const FILE_LIKE_URI: u32 = 0x2000;
pub const MAIL_TO_LIKE_URI: u32 = 0x4000;
pub const V1_UNKNOWN_URI: u32 = 0x10000;
pub const SIMPLE_USER_SYNTAX: u32 = 0x20000;
pub const ALLOW_DOS_PATH: u32 = 0x100000;
pub const PATH_IS_ROOTED: u32 = 0x200000;
pub const CONVERT_PATH_SLASHES: u32 = 0x400000;
pub const COMPRESS_PATH: u32 = 0x800000;
pub const CANONICALIZE_AS_FILE_PATH: u32 = 0x1000000;
pub const UNESCAPE_DOTS_AND_SLASHES: u32 = 0x2000000;
pub const ALLOW_IDN: u32 = 0x4000000;
pub const ALLOW_IRI_PARSING: u32 = 0x10000000;

const INTERNET_HOST: u32 = ALLOW_DNS_HOST | ALLOW_IPV4_HOST | ALLOW_IPV6_HOST;
const COMPONENTS: u32 = MAY_HAVE_USER_INFO | MAY_HAVE_PORT | MAY_HAVE_PATH | MAY_HAVE_FRAGMENT;
const I18N: u32 = ALLOW_IDN | ALLOW_IRI_PARSING;
const INTERNET: u32 =
    MUST_HAVE_AUTHORITY | COMPONENTS | ALLOW_UNC_HOST | INTERNET_HOST | PATH_IS_ROOTED | I18N;
const NORMAL_PATH: u32 = CONVERT_PATH_SLASHES | COMPRESS_PATH | CANONICALIZE_AS_FILE_PATH;
const HTTP: u32 = INTERNET | MAY_HAVE_QUERY | NORMAL_PATH;
const FTP: u32 = INTERNET | NORMAL_PATH;
const NEWS: u32 = MAY_HAVE_PATH | MAY_HAVE_FRAGMENT | ALLOW_IRI_PARSING;
const FILE: u32 = MUST_HAVE_AUTHORITY
    | ALLOW_EMPTY_HOST
    | ALLOW_UNC_HOST
    | INTERNET_HOST
    | MAY_HAVE_PATH
    | MAY_HAVE_QUERY
    | MAY_HAVE_FRAGMENT
    | FILE_LIKE_URI
    | PATH_IS_ROOTED
    | ALLOW_DOS_PATH
    | NORMAL_PATH
    | UNESCAPE_DOTS_AND_SLASHES
    | I18N;
const UNKNOWN: u32 = V1_UNKNOWN_URI
    | OPTIONAL_AUTHORITY
    | COMPONENTS
    | MAY_HAVE_QUERY
    | ALLOW_EMPTY_HOST
    | ALLOW_UNC_HOST
    | INTERNET_HOST
    | PATH_IS_ROOTED
    | ALLOW_DOS_PATH
    | CONVERT_PATH_SLASHES
    | COMPRESS_PATH
    | I18N;
const NET_PIPE: u32 = MUST_HAVE_AUTHORITY
    | MAY_HAVE_PATH
    | MAY_HAVE_QUERY
    | MAY_HAVE_FRAGMENT
    | INTERNET_HOST
    | PATH_IS_ROOTED
    | NORMAL_PATH
    | UNESCAPE_DOTS_AND_SLASHES
    | I18N;

pub(super) fn catalog(name: &str, unix_file: bool) -> (i32, u32) {
    let (port, flags) = match name {
        "http" | "ws" => (80, HTTP),
        "https" | "wss" => (443, HTTP),
        "ftp" => (21, FTP),
        "file" => (
            -1,
            if unix_file {
                FILE & !CONVERT_PATH_SLASHES
            } else {
                FILE
            },
        ),
        "vsmacros" => (-1, FILE & !(MAY_HAVE_QUERY | PATH_IS_ROOTED)),
        "gopher" => (70, INTERNET),
        "nntp" => (119, INTERNET),
        "telnet" => (23, INTERNET),
        "news" | "uuid" => (-1, NEWS),
        "ldap" => (389, INTERNET | ALLOW_EMPTY_HOST | MAY_HAVE_QUERY),
        "mailto" => (
            25,
            ALLOW_EMPTY_HOST
                | ALLOW_UNC_HOST
                | INTERNET_HOST
                | COMPONENTS
                | MAY_HAVE_QUERY
                | MAIL_TO_LIKE_URI
                | I18N,
        ),
        "net.pipe" => (-1, NET_PIPE),
        "net.tcp" => (808, NET_PIPE | MAY_HAVE_PORT),
        _ => (-1, UNKNOWN),
    };
    (port, flags | SIMPLE_USER_SYNTAX)
}
