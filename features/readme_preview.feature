Feature: Read a project's README in its details
  As a developer browsing old projects
  I want the README to look like it does on a code host
  So that I can recognize the project without opening it

  Scenario: Tables keep their rows and columns
    Given a project README contains a Markdown table
    When I open the project's details
    Then the table is shown with its header, rows and alignment

  Scenario: Formatting is shown and nothing runs
    Given a README with lists, emphasis, code, links, images and raw HTML
    When I open the project's details
    Then lists, emphasis and code are formatted
    But links do not open, images are not loaded and HTML is shown as text
