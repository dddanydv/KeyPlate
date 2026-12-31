import { mount } from "svelte";
import "./app.css";
import "./print.css";
import "./paper.css";
import "./maintenance.css";
import App from "./App.svelte";

mount(App, {
  target: document.getElementById("app")!,
});