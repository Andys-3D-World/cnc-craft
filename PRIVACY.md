# Privacy Policy / Datenschutz – CNC Craft

**English**

CNC Craft does not collect, store or transmit any personal data. There is no telemetry, no analytics and no account.

This program will not transfer any information to other networked systems unless specifically requested by the
user or the person installing or operating it. The only exceptions are:

- **Update check:** once a day CNC Craft asks the public GitHub API (`api.github.com`) for the latest release
  version. No data about the user, their drawings or machines is sent; GitHub only sees the usual connection data
  (IP address). It can be turned off in the app: ⓘ (top right) → “Check automatically at start”.
- **The user's own devices:** connections to CNC machines (USB, Telnet/Wi-Fi), cameras and the 📡 network search
  only go to devices in the user's own local network and only when the user starts them.
- **Phone view:** only while the user has switched it on (off after every program start), CNC Craft offers a small web
  page with position, progress, Pause and Stop to devices in the same local network. It needs a code, is not encrypted
  and contacts no outside service; its port (8470–8479) must not be opened to the internet.
- **AI access (MCP):** off by default. While the user has switched it on, an AI program on the same computer (e.g. Claude)
  can read and change the drawing. CNC Craft itself only listens on this computer (`127.0.0.1`, with a key that changes at
  every start) and sends nothing to the internet. The AI program, however, usually sends what it reads – the drawing,
  names and texts in it – to its provider; the privacy policy of that provider applies.
- **Installing an update:** only when the user clicks “Update now”, the new version is downloaded from
  `github.com` (the project's release page).
- **Smart workshop devices:** if the user adds devices (e.g. Shelly, Tasmota, Home Assistant) under *Workshop (dust extractor, compressor …)*,
  CNC Craft sends the configured HTTP or MQTT messages to them when a job starts and ends. These connections are not
  encrypted (plain HTTP/MQTT), so only use them in your own local network. Passwords and keys for these devices are
  stored unencrypted in the local settings file.
- **Workshop sync:** if the user chooses a sync folder, the tool, laser and plasma libraries are written there. If
  that folder is inside a cloud service (Dropbox, OneDrive, iCloud …), the libraries are uploaded by that service.
- **Bug report:** the report window only opens a pre-filled GitHub page in the browser when the user clicks it. Nothing
  is sent before the user submits that page, and only the information they ticked is included.
- **Report my machine:** works the same way. After a job without errors the program may ask whether you want to report your
  machine; the answer is only stored on your computer. The window shows the whole text before the browser opens.
- **Links** (firmware downloads, help pages) are only opened in the browser when the user clicks them.

All settings and libraries are stored locally on the user's computer (app data folder, shown in ⓘ).

**Deutsch**

CNC Craft sammelt, speichert und sendet keine persönlichen Daten – keine Telemetrie, keine Statistik, kein Konto.
Einzige automatische Verbindung ist die tägliche Update-Prüfung bei GitHub (abschaltbar unter ⓘ). Verbindungen zu
Maschinen, Kameras und die 📡-Suche gehen nur zu Geräten im eigenen Heimnetz und nur, wenn du sie startest.
Einstellungen und Bibliotheken bleiben auf deinem Rechner. „Jetzt aktualisieren“ lädt die neue Version von github.com.
„Fehler melden“ und „Meine Maschine melden“ öffnen nur eine ausgefüllte GitHub-Seite im Browser; abgeschickt wird erst, wenn du es dort tust.
Geräte der smarten Werkstatt (Shelly, Tasmota, Home Assistant …) bekommen unverschlüsselte HTTP-/MQTT-Nachrichten –
nur im eigenen Netz nutzen; ihre Passwörter/Schlüssel liegen unverschlüsselt in der Einstellungsdatei. Liegt der
Sync-Ordner der Werkstatt in einer Cloud (Dropbox, OneDrive …), lädt dieser Dienst die Bibliotheken hoch. Die Handy-Ansicht bietet nur, solange du sie
eingeschaltet hast, Geräten im selben Heimnetz eine kleine Seite an (mit Code, nicht verschlüsselt, ohne fremden Dienst).
Der KI-Zugriff (MCP) ist ab Werk aus. Solange du ihn einschaltest, kann ein KI-Programm auf demselben Rechner (z. B.
Claude) die Zeichnung lesen und ändern. CNC Craft selbst sendet dabei nichts ins Internet; das KI-Programm schickt aber
meist das Gelesene (Zeichnung, Namen, Texte) an seinen Anbieter – dafür gilt dessen Datenschutzerklärung.

The privacy policy of the website is at https://andys-3d-world.github.io/cnc-craft/privacy.html
(Datenschutzerklärung der Webseite: https://andys-3d-world.github.io/cnc-craft/de/datenschutz.html).

Contact / Kontakt: https://github.com/Andys-3D-World/cnc-craft/issues
