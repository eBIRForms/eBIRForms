// The one mail-provider table: server, port, user-name rule, guidance and links. The picker, saved-profile reopening,
// and the summary all read this table; the provider links were checked on 2026-11-30.
export interface MailProvider {
  key: string;
  label: string;
  server: string | null;
  port: number | null;
  userRule: string;
  hint: string;
  appPasswordUrl: string | null;
  disabled?: boolean;
}

export const SSL_PORT_GUIDANCE = "use the provider's SSL/TLS port";

export const MAIL_PROVIDERS: MailProvider[] = [
  {
    key: "gmail",
    label: "Gmail and Workspace",
    server: "imap.gmail.com",
    port: 993,
    userRule: "Use the full Gmail or Workspace email address.",
    hint: "Turn on 2-Step Verification, then make a 16-letter app password for Buwiz Forms.",
    appPasswordUrl: "https://support.google.com/mail/answer/185833",
  },
  {
    key: "yahoo",
    label: "Yahoo Mail",
    server: "imap.mail.yahoo.com",
    port: 993,
    userRule: "Use the full Yahoo email address.",
    hint: "Create a third-party app password in Yahoo Account Security.",
    appPasswordUrl: "https://help.yahoo.com/kb/generate-app-passwords-sln15241.html",
  },
  {
    key: "icloud",
    label: "iCloud Mail",
    server: "imap.mail.me.com",
    port: 993,
    userRule: "Try only the name before @icloud.com; if the server refuses it, use the full email address.",
    hint: "Turn on two-factor authentication and generate an app-specific password.",
    appPasswordUrl: "https://support.apple.com/en-us/102654",
  },
  {
    key: "fastmail",
    label: "Fastmail",
    server: "imap.fastmail.com",
    port: 993,
    userRule: "Use the full Fastmail email address, including the domain.",
    hint: "Create an app password in Settings → Privacy & Security. Basic plans do not include IMAP.",
    appPasswordUrl: "https://www.fastmail.help/hc/en-us/articles/360058752854-App-passwords",
  },
  {
    key: "zoho",
    label: "Zoho Mail",
    server: "imap.zoho.com",
    port: 993,
    userRule: "Use the full Zoho email address.",
    hint: "Enable IMAP access in Zoho Mail; with multi-factor authentication, use an application-specific password. Zoho Organization mailboxes on a custom domain use imappro.zoho.com:993.",
    appPasswordUrl: "https://help.zoho.com/portal/en/kb/accounts/manage-your-zoho-account/articles/mfa-application-specific-passwords",
  },
  {
    key: "microsoft",
    label: "Microsoft (Outlook, Hotmail, Live, Microsoft 365)",
    server: null,
    port: null,
    userRule: "",
    hint: "Microsoft accounts need a sign-in this app does not have, so an app password cannot be used here. Use a mailbox at one of the other providers, or leave receipt tracking off and check Microsoft mail yourself.",
    appPasswordUrl: null,
    disabled: true,
  },
  {
    key: "other",
    label: "Other",
    server: null,
    port: 993,
    userRule: "Use the user name your mail provider gives for IMAP.",
    hint: "The connection uses SSL/TLS as soon as it connects. There is no plain-IMAP or STARTTLS mode.",
    appPasswordUrl: null,
  },
];

export function mailProvider(key: string): MailProvider {
  return MAIL_PROVIDERS.find((provider) => provider.key === key) ?? MAIL_PROVIDERS[MAIL_PROVIDERS.length - 1];
}

/** The preset a stored server/port belongs to. Unknown pairs and an absent server are Other. */
export function mailProviderFor(host: string | null | undefined, port: number | null | undefined): MailProvider {
  const normalized = (host ?? "").trim().toLowerCase();
  const effectivePort = port ?? 993;
  return MAIL_PROVIDERS.find((provider) => provider.server === normalized && provider.port === effectivePort) ?? mailProvider("other");
}
