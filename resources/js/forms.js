import { notify, request } from './http';

/** Takenbord: één dialoog voor nieuw en aanpassen. */
export function taskBoard(empty, initial) {
    return {
        task: { ...initial },
        classChosen: initial.hero_class !== '',

        openForm(task = empty) {
            this.task = { ...task };
            this.classChosen = task.hero_class !== '';
            this.$dispatch('open-dialog', 'task-form');
        },

        // nieuwe taak zonder gekozen klasse: stel er een voor op basis van de titel
        async suggestClass() {
            if (this.task.id || this.classChosen || this.task.hero_class || !this.task.title.trim()) {
                return;
            }

            const response = await fetch(`/taken/klasse?${new URLSearchParams({ title: this.task.title })}`, {
                headers: { Accept: 'application/json' },
            });

            if (response.ok && !this.classChosen) {
                this.task.hero_class = (await response.json()).class ?? '';
            }
        },
    };
}

let nextItem = 0;
const toItem = (text) => ({ id: nextItem++, text });

/** Receptformulier; een geïmporteerd recept vult alleen de velden in, opslaan doet de gebruiker. */
export function recipeForm(values, isNew) {
    return {
        title: values.title ?? '',
        servings: values.servings ?? '',
        instructions: values.instructions ?? '',
        tags: values.tags ?? '',
        items: (values.items ?? []).filter(Boolean).map(toItem),
        newItem: '',
        url: '',
        busy: false,

        init() {
            // "Naar Takkie": het recept zit in het fragment, dat de browser nooit naar de server stuurt
            if (!isNew || !location.hash.startsWith('#import=')) {
                return;
            }

            let data = null;
            try {
                data = JSON.parse(decodeURIComponent(location.hash.slice(8)));
            } catch {
                // geen geldige gegevens: zelfde melding als zonder recept
            }
            history.replaceState(history.state, '', location.pathname);

            if (data?.recipe) {
                this.fill('/recipes/import-schema', { recipe: data.recipe, url: data.url });
            } else {
                notify('error', 'Geen recept gevonden op deze pagina');
            }
        },

        addItem() {
            const text = this.newItem.trim();

            if (text) {
                this.items.push(toItem(text));
            }

            this.newItem = '';
        },

        async importUrl() {
            if (await this.fill('/recipes/import', { url: this.url })) {
                this.url = '';
            }
        },

        async fill(endpoint, data) {
            this.busy = true;

            try {
                const recipe = await request('POST', endpoint, data);
                this.title = recipe.title || this.title;
                this.servings = recipe.servings ?? this.servings;
                this.items = recipe.items.map(toItem);
                this.tags = recipe.tags;
                this.instructions = recipe.instructions;
                notify('success', 'Recept opgehaald. Controleer het en sla op.');

                return true;
            } catch (error) {
                notify('error', error.message);

                return false;
            } finally {
                this.busy = false;
            }
        },
    };
}
