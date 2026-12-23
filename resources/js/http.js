export function notify(type, message) {
    window.dispatchEvent(new CustomEvent('toast', { detail: { type, message } }));
}

/** JSON heen en terug; een weigering of validatiefout wordt een Error met de melding voor de gebruiker. */
export async function request(method, url, data) {
    const response = await fetch(url, {
        method,
        headers: {
            Accept: 'application/json',
            'Content-Type': 'application/json',
            'X-CSRF-TOKEN': document.querySelector('meta[name="csrf-token"]').content,
        },
        body: data && JSON.stringify(data),
    });
    const body = await response.json().catch(() => ({}));

    if (!response.ok) {
        const error = Object.values(body.errors ?? {})[0]?.[0];
        throw new Error(error ?? (response.status === 422 && body.message ? body.message : 'Dat lukte niet. Ververs de pagina en probeer het opnieuw.'));
    }

    return body;
}
