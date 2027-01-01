/* The short names of MeoOS's services in firewall rules (docs/firewall.md): the one table of the "firewall"
 * command (net/fw_core.c) and of System Settings (user/lib/net.c). No dependencies. */
#pragma once

/* The service that `word` stands for, or `word` itself */
static inline const char *fw_service_alias(const char *word)
{
    static const char *const table[][2] = { { "ssh", "sshd" }, { "http", "httpd" } };
    for (unsigned i = 0; i < sizeof(table) / sizeof(table[0]); i++) {
        const char *a = table[i][0], *b = word;
        while (*a && *a == *b) a++, b++;
        if (*a == *b) return table[i][1];
    }
    return word;
}
