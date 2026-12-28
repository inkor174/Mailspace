# Thunderbird ISPDB snapshot

`src/lib/ispdb-snapshot.json` is generated from the XML files in
[thunderbird/autoconfig](https://github.com/thunderbird/autoconfig/tree/master/ispdb).
The upstream revision and date are recorded in the JSON file. The source XML is
licensed under Mozilla Public License 2.0; see [LICENSE](LICENSE).

The snapshot contains domain aliases and IMAP configuration facts extracted by
`scripts/update-ispdb.ps1`. The generator and MailSpace's discovery code are
maintained separately from the upstream XML. Regenerate by cloning the upstream
repository and running:

```powershell
./scripts/update-ispdb.ps1 -SourceDirectory ./work/thunderbird-autoconfig
```
