"""The one error type of the tool, and the exit codes of the command (docs/senapp.md, "Exit codes")."""

EXIT_OK, EXIT_FAILED, EXIT_USAGE, EXIT_ENVIRONMENT, EXIT_NO_SESSION, EXIT_TIMEOUT = 0, 1, 2, 3, 4, 5


class SenError(Exception):
    """A failure the user can act on: `code` is a stable word, `fix` a command or one sentence."""

    def __init__(self, code, message, fix="", exit_code=EXIT_FAILED, **details):
        super().__init__(message)
        self.code, self.message, self.fix, self.exit_code, self.details = code, message, fix, exit_code, details

    def as_dict(self):
        d = {"code": self.code, "message": self.message, "fix": self.fix}
        d.update(self.details)
        return d
