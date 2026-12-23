import { notify, request } from './http';

// Pushmeldingen in de browser (port van vinkie src/lib/push.ts).
// De server krijgt alleen het abonnement; versturen gebeurt door `takkie reminders:send`.

export function pushSupported() {
    return 'serviceWorker' in navigator && 'PushManager' in window && 'Notification' in window;
}

function urlBase64ToUint8Array(base64String) {
    const padding = '='.repeat((4 - (base64String.length % 4)) % 4);
    const base64 = (base64String + padding).replace(/-/g, '+').replace(/_/g, '/');
    const raw = atob(base64);

    return Uint8Array.from(raw, (char) => char.charCodeAt(0));
}

export async function registerPushWorker() {
    if (!pushSupported()) {
        return null;
    }

    return navigator.serviceWorker.register('/sw.js');
}

export async function getExistingSubscription() {
    if (!pushSupported()) {
        return null;
    }

    const registration = await navigator.serviceWorker.getRegistration('/sw.js');

    return registration ? registration.pushManager.getSubscription() : null;
}

export async function subscribe(vapidPublicKey) {
    if (!pushSupported()) {
        throw new Error('Meldingen worden niet ondersteund op dit apparaat.');
    }

    if (!vapidPublicKey) {
        throw new Error('Meldingen zijn nog niet ingesteld op de server.');
    }

    const permission = await Notification.requestPermission();

    if (permission !== 'granted') {
        throw new Error('Meldingen zijn geblokkeerd in je browser.');
    }

    const registration = await registerPushWorker();
    await navigator.serviceWorker.ready;

    return (
        (await registration.pushManager.getSubscription()) ??
        (await registration.pushManager.subscribe({
            userVisibleOnly: true,
            applicationServerKey: urlBase64ToUint8Array(vapidPublicKey),
        }))
    );
}

export function contentEncoding() {
    return (PushManager.supportedContentEncodings ?? ['aesgcm'])[0] ?? 'aes128gcm';
}

export function timezone() {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || 'Europe/Amsterdam';
}

/** Alpine-component voor de kaart "Meldingen" op /profiel. */
export function takkieNotifications(settings) {
    return {
        ...settings, // vapidPublicKey, enabled, times, onlyAssigned, max
        supported: pushSupported(),
        busy: false,
        deviceOn: false,

        async init() {
            this.deviceOn = !!(await getExistingSubscription());
        },

        toggle() {
            return this.run(async () => {
                let subscription = null;

                if (!this.enabled) {
                    const created = await subscribe(this.vapidPublicKey);
                    subscription = { ...created.toJSON(), content_encoding: contentEncoding() };
                }

                await this.persist(!this.enabled, subscription);
                this.enabled = !this.enabled;
                this.deviceOn = this.enabled || this.deviceOn;
                notify('success', this.enabled ? 'Meldingen staan aan' : 'Meldingen staan uit');
            });
        },

        save() {
            return this.run(async () => {
                await this.persist(this.enabled);
                notify('success', 'Meldingsinstellingen opgeslagen');
            });
        },

        turnOffDevice() {
            return this.run(async () => {
                const subscription = await getExistingSubscription();

                if (subscription) {
                    await request('DELETE', '/profiel/meldingen/apparaat', { endpoint: subscription.endpoint });
                    await subscription.unsubscribe();
                }

                this.deviceOn = false;
                notify('success', 'Dit apparaat ontvangt geen meldingen meer');
            });
        },

        async persist(enabled, subscription = null) {
            const { times } = await request('POST', '/profiel/meldingen', {
                enabled,
                times: this.times,
                only_assigned: this.onlyAssigned,
                timezone: timezone(),
                subscription,
            });
            this.times = times;
        },

        async run(action) {
            this.busy = true;

            try {
                await action();
            } catch (error) {
                notify('error', error?.message ?? 'Meldingen konden niet worden aangezet');
            } finally {
                this.busy = false;
            }
        },
    };
}
