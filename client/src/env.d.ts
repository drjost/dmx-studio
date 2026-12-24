// Style sheets imported for their side effect (app.css, ADR-0042).
declare module "*.css";

// Files read as text, e.g. by the tests of the shared look (NFR-056, NFR-057).
declare module "*?raw" {
  const text: string;
  export default text;
}
