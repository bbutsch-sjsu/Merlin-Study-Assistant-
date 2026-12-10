# Website blocking on Windows

Click **Start session** and keep using your usual browser. The Wizard applies the website list for the duration of the session. End the session to release it. No network configuration, browser restart, developer mode, or extension installation is part of this flow.

The Wizard temporarily supplies a proxy auto-configuration (PAC) script to the current Windows account. Allowed requests go directly to their destination. Requests to blocked domains and their subdomains go to a loopback listener that rejects them. A more specific domain exception wins. The Wizard does not decrypt HTTPS, install certificates, change DNS, or keep a browsing log.

This covers new requests in browsers that honor the Windows proxy configuration. Existing pages, established connections, cached content and applications with their own network settings can remain available. This is a focus aid, not device lockdown. If an existing proxy or a discovered network configuration conflicts, the Wizard leaves it alone and reports that blocking could not start.

The helper saves the original configuration before making a change and restores it on session end or when its connection to the Wizard closes. If the machine loses power, the next launch checks for an interrupted session. Recovery only replaces a configuration still owned by the Wizard.

On the Session screen, choose **Firefox** or **Chromium** for exact-page rules and feed cleanup. Selecting one opens its separate study profile and loads the extension. Enable browsers during installation or with **Add** in Settings. The Session picker never installs a browser. Chromium setup uses WinGet’s Hibbiki.Chromium package. Choose **My usual browser** to return to Windows whole-site blocking.
