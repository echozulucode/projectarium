Feature: License detection
  As a developer browsing my projects
  I want each project's license recognized from its license file
  So that I can filter projects by license without opening them

  Scenario Outline: Common license texts are recognized
    Given a project whose license file holds the standard <license> wording
    When the project is indexed
    Then its license reads <label>

    Examples:
      | license    | label      |
      | MIT        | MIT        |
      | Apache 2.0 | Apache-2.0 |

  Scenario: A choice of two licenses
    Given a project ships separate MIT and Apache license files
    When the project is indexed
    Then its license reads that either license applies

  Scenario: Unknown wording stays unrecognized
    Given a project's license file holds its own terms
    When the project is indexed
    Then its license reads unrecognized
