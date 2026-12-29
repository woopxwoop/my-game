// The settings window. Checking and saving happen in src/settings.rs.
const { invoke } = window.__TAURI__.core;
const form = document.querySelector('form');
const save = document.querySelector('#save');
const message = document.querySelector('#message');
const reveal = document.querySelector('#reveal');
const texts = ['canvasFeedUrl', 'port', 'hostAddress', 'blockedApps', 'pollSeconds'];

let savedPort = '';

function say(text, isError = false) {
	message.textContent = text;
	message.classList.toggle('error', isError);
}

/** Show only the fields for the chosen kind of computer. Disabled ones aren't checked. */
function showFields() {
	const hosts = form.elements.hosts.value === 'yes';
	for (const [id, shown] of [['host', hosts], ['other', !hosts]]) {
		const fields = document.getElementById(id);
		fields.hidden = fields.disabled = !shown;
	}
}

async function load() {
	const settings = await invoke('load_settings');
	form.elements.hosts.value = settings.hosts ? 'yes' : 'no';
	for (const name of texts) form.elements[name].value = settings[name];
	savedPort = settings.port;
	showFields();
}

form.addEventListener('change', showFields);
form.addEventListener('input', () => say(''));

reveal.addEventListener('click', () => {
	const input = form.elements.canvasFeedUrl;
	const show = input.type === 'password';
	input.type = show ? 'text' : 'password';
	reveal.textContent = show ? 'Hide' : 'Show';
});

document.querySelector('#file').addEventListener('click', () => invoke('show_settings_file'));

form.addEventListener('submit', async (event) => {
	event.preventDefault();
	const settings = { hosts: form.elements.hosts.value === 'yes' };
	for (const name of texts) settings[name] = form.elements[name].value;
	save.disabled = true;
	say('Saving…');
	try {
		const problem = await invoke('save_settings', { settings });
		const portChanged = settings.hosts && settings.port !== savedPort;
		await load();
		if (problem) say(`Saved, but tasks didn't sync.\n${problem}`, true);
		else if (portChanged) say(`Saved. For your other devices, run this in PowerShell:\ntailscale serve --bg ${savedPort}`);
		else say('Saved.');
	} catch (e) {
		say(String(e), true);
	} finally {
		save.disabled = false;
	}
});

load().catch((e) => say(String(e), true));
