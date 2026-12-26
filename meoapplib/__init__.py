"""The code behind the `meoapp` command (docs/sdk.md, docs/sdk-design.md section 2.6).

Every operation is a function that takes plain values and returns a dict (the command's JSON answer) or raises
errors.MeoError. cli.py is one front end over these functions; another one (an MCP server) can be added
beside it without touching them."""

# The names a later renaming changes: each is defined here and nowhere else in the tool.
PRODUCT = "MeoOS"       # the operating system, in text shown to people
TOOL = "meoapp"         # this command
CRATE = "meosdk"        # the Rust crate apps depend on (sdk/<CRATE>)
VERSION = "0.1.0"
